#include "configmanager_snapshot.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QMap>
#include <QProcess>
#include <QSaveFile>
#include <QTextStream>

using konvert::config_detail::migrateActionId;
using konvert::config_detail::normalizeLargerConvertPolicy;

static QString stripTomlComment(const QString &raw) {
    bool inDouble = false;
    bool inSingle = false;
    bool escaped = false;
    for (int i = 0; i < raw.size(); ++i) {
        const QChar ch = raw.at(i);
        if (escaped) {
            escaped = false;
            continue;
        }
        if (inDouble && ch == '\\') {
            escaped = true;
            continue;
        }
        if (!inSingle && ch == '"') {
            inDouble = !inDouble;
        } else if (!inDouble && ch == '\'') {
            inSingle = !inSingle;
        } else if (!inDouble && !inSingle && ch == '#') {
            return raw.left(i).trimmed();
        }
    }
    return raw.trimmed();
}

static QString unescapeTomlBasicString(const QString &inner) {
    QString out;
    out.reserve(inner.size());
    for (int i = 0; i < inner.size(); ++i) {
        const QChar ch = inner.at(i);
        if (ch != QLatin1Char('\\') || i + 1 >= inner.size()) {
            out.append(ch);
            continue;
        }
        const QChar next = inner.at(++i);
        switch (next.unicode()) {
            case '\\': out.append(QLatin1Char('\\')); break;
            case '"':  out.append(QLatin1Char('"'));  break;
            case 'n':  out.append(QLatin1Char('\n')); break;
            case 'r':  out.append(QLatin1Char('\r')); break;
            case 't':  out.append(QLatin1Char('\t')); break;
            case 'b':  out.append(QLatin1Char('\b')); break;
            case 'f':  out.append(QLatin1Char('\f')); break;
            case 'u':
            case 'U': {
                const int hexLen = (next == QLatin1Char('u')) ? 4 : 8;
                if (i + hexLen < inner.size()) {
                    bool ok = false;
                    const uint cp = inner.mid(i + 1, hexLen).toUInt(&ok, 16);
                    if (ok && cp <= 0x10FFFFu) {
                        const char32_t u32 = static_cast<char32_t>(cp);
                        out.append(QString::fromUcs4(&u32, 1));
                        i += hexLen;
                        break;
                    }
                }
                out.append(QLatin1Char('\\'));
                out.append(next);
                break;
            }
            default:
                out.append(QLatin1Char('\\'));
                out.append(next);
                break;
        }
    }
    return out;
}

static QString unquoteTomlString(QString val) {
    val = val.trimmed();
    if (val.size() >= 2 && val.startsWith(QLatin1Char('\'')) && val.endsWith(QLatin1Char('\''))) {
        // TOML literal strings ('...') perform no backslash escaping.
        return val.mid(1, val.size() - 2);
    }
    if (val.size() >= 2 && val.startsWith(QLatin1Char('"')) && val.endsWith(QLatin1Char('"'))) {
        return unescapeTomlBasicString(val.mid(1, val.size() - 2));
    }
    return val;
}

static QString escapeTomlString(const QString &val) {
    QString out;
    out.reserve(val.size());
    for (const QChar ch : val) {
        switch (ch.unicode()) {
            case '\\': out += QStringLiteral("\\\\"); break;
            case '"':  out += QStringLiteral("\\\""); break;
            case '\n': out += QStringLiteral("\\n");  break;
            case '\r': out += QStringLiteral("\\r");  break;
            case '\t': out += QStringLiteral("\\t");  break;
            case '\b': out += QStringLiteral("\\b");  break;
            case '\f': out += QStringLiteral("\\f");  break;
            default:
                if (ch.unicode() < 0x20 || ch.unicode() == 0x7F) {
                    out += QStringLiteral("\\u%1").arg(static_cast<uint>(ch.unicode()), 4, 16, QLatin1Char('0'));
                } else {
                    out.append(ch);
                }
                break;
        }
    }
    return out;
}


static int findUnquotedChar(const QString &text, QChar target, int from = 0) {
    bool inDouble = false;
    bool inSingle = false;
    bool escaped = false;
    for (int i = from; i < text.size(); ++i) {
        const QChar ch = text.at(i);
        if (escaped) {
            escaped = false;
            continue;
        }
        if (inDouble && ch == QLatin1Char('\\')) {
            escaped = true;
            continue;
        }
        if (!inSingle && ch == QLatin1Char('"')) {
            inDouble = !inDouble;
        } else if (!inDouble && ch == QLatin1Char('\'')) {
            inSingle = !inSingle;
        } else if (!inDouble && !inSingle && ch == target) {
            return i;
        }
    }
    return -1;
}

static void parseTomlArrayItems(const QString &fragment, QStringList &target, bool migrateAction) {
    bool inDouble = false;
    bool inSingle = false;
    bool escaped = false;
    int start = 0;

    auto emitToken = [&](const QString &rawToken) {
        QString cleaned = unquoteTomlString(rawToken);
        if (migrateAction) {
            cleaned = migrateActionId(cleaned);
        }
        if (!cleaned.isEmpty() && !target.contains(cleaned)) {
            target.append(cleaned);
        }
    };

    for (int i = 0; i < fragment.size(); ++i) {
        const QChar ch = fragment.at(i);
        if (escaped) {
            escaped = false;
            continue;
        }
        if (inDouble && ch == QLatin1Char('\\')) {
            escaped = true;
            continue;
        }
        if (!inSingle && ch == QLatin1Char('"')) {
            inDouble = !inDouble;
        } else if (!inDouble && ch == QLatin1Char('\'')) {
            inSingle = !inSingle;
        } else if (!inDouble && !inSingle && ch == QLatin1Char(',')) {
            emitToken(fragment.mid(start, i - start));
            start = i + 1;
        }
    }
    emitToken(fragment.mid(start));
}

static void updateTomlBracketDepth(const QString &strippedLine, int &bracketDepth) {
    bool inDouble = false;
    bool inSingle = false;
    bool escaped = false;
    for (int i = 0; i < strippedLine.size(); ++i) {
        const QChar ch = strippedLine.at(i);
        if (escaped) {
            escaped = false;
            continue;
        }
        if (inDouble && ch == QLatin1Char('\\')) {
            escaped = true;
            continue;
        }
        if (!inSingle && ch == QLatin1Char('"')) {
            inDouble = !inDouble;
        } else if (!inDouble && ch == QLatin1Char('\'')) {
            inSingle = !inSingle;
        } else if (!inDouble && !inSingle) {
            if (ch == QLatin1Char('[') || ch == QLatin1Char('{')) {
                ++bracketDepth;
            } else if ((ch == QLatin1Char(']') || ch == QLatin1Char('}')) && bracketDepth > 0) {
                --bracketDepth;
            }
        }
    }
}

static bool parseTomlSectionHeader(const QString &strippedLine, QString &outSection) {
    if (strippedLine.size() >= 4 && strippedLine.startsWith(QLatin1String("[[")) && strippedLine.endsWith(QLatin1String("]]"))) {
        outSection = strippedLine.mid(2, strippedLine.size() - 4).trimmed();
        return !outSection.isEmpty();
    }
    if (strippedLine.size() >= 2 && strippedLine.startsWith(QLatin1Char('[')) && strippedLine.endsWith(QLatin1Char(']'))) {
        outSection = strippedLine.mid(1, strippedLine.size() - 2).trimmed();
        return !outSection.isEmpty();
    }
    return false;
}

static bool isKnownConfigSection(const QString &section) {
    return section == QLatin1String("general")
        || section == QLatin1String("context_menu")
        || section == QLatin1String("image")
        || section == QLatin1String("video")
        || section == QLatin1String("audio")
        || section == QLatin1String("document");
}

static bool isKnownConfigKey(const QString &section, const QString &key) {
    if (section == QLatin1String("general")) {
        return key == QLatin1String("notification_enabled")
            || key == QLatin1String("output_directory")
            || key == QLatin1String("language")
            || key == QLatin1String("naming_mode")
            || key == QLatin1String("delete_original")
            || key == QLatin1String("skip_same_ext")
            || key == QLatin1String("skip_if_larger")
            || key == QLatin1String("discord_target_size")
            || key == QLatin1String("auto_strip_metadata")
            || key == QLatin1String("larger_convert_policy");
    }
    if (section == QLatin1String("context_menu")) {
        return key == QLatin1String("dolphin_top_level")
            || key == QLatin1String("dolphin_flat_menu")
            || key == QLatin1String("enabled_actions")
            || key == QLatin1String("pinned_actions");
    }
    if (section == QLatin1String("image")) {
        return key == QLatin1String("quality") || key == QLatin1String("lossless");
    }
    if (section == QLatin1String("video")) {
        return key == QLatin1String("crf")
            || key == QLatin1String("preset")
            || key == QLatin1String("lossless")
            || key == QLatin1String("hwaccel");
    }
    if (section == QLatin1String("audio")) {
        return key == QLatin1String("bitrate");
    }
    if (section == QLatin1String("document")) {
        return key == QLatin1String("pdf_dpi");
    }
    return false;
}

static QString joinTrimmedLines(QStringList lines) {
    while (!lines.isEmpty() && lines.first().trimmed().isEmpty()) {
        lines.removeFirst();
    }
    while (!lines.isEmpty() && lines.last().trimmed().isEmpty()) {
        lines.removeLast();
    }
    return lines.join(QLatin1Char('\n'));
}


bool ConfigManager::loadFallbackToSnapshot(const QString &path, ConfigSnapshot &snap) {
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly | QIODevice::Text)) {
        return false;
    }

    QTextStream in(&file);
    QString currentSection;
    QStringList parsedActions;
    QStringList parsedPinned;
    bool seenEnabledActions = false;
    bool seenPinnedActions = false;
    QString activeContextArray;
    int bracketDepth = 0;

    while (!in.atEnd()) {
        QString line = stripTomlComment(in.readLine());
        if (line.isEmpty()) continue;

        if (bracketDepth == 0 && activeContextArray.isEmpty()) {
            QString newSection;
            if (parseTomlSectionHeader(line, newSection)) {
                currentSection = newSection;
                activeContextArray.clear();
                continue;
            }
        }

        if (currentSection == "context_menu") {
            if (!activeContextArray.isEmpty()) {
                const int endBracket = findUnquotedChar(line, QLatin1Char(']'));
                const bool closing = (endBracket != -1);
                const QString slice = closing ? line.left(endBracket) : line;
                QStringList &dest = (activeContextArray == "pinned_actions") ? parsedPinned : parsedActions;
                parseTomlArrayItems(slice, dest, true);
                updateTomlBracketDepth(line, bracketDepth);
                if (closing) {
                    activeContextArray.clear();
                }
                continue;
            }

            if (bracketDepth > 0) {
                updateTomlBracketDepth(line, bracketDepth);
                continue;
            }

            const int eqIdx = line.indexOf('=');
            if (eqIdx <= 0) {
                updateTomlBracketDepth(line, bracketDepth);
                continue;
            }
            const QString key = line.left(eqIdx).trimmed();
            const QString val = line.mid(eqIdx + 1).trimmed();

            if (key == "enabled_actions" || key == "pinned_actions") {
                QStringList &dest = (key == "pinned_actions") ? parsedPinned : parsedActions;
                if (key == "pinned_actions") {
                    seenPinnedActions = true;
                } else {
                    seenEnabledActions = true;
                }
                dest.clear();
                const int startBracket = findUnquotedChar(val, QLatin1Char('['));
                const int endBracket = (startBracket != -1)
                    ? findUnquotedChar(val, QLatin1Char(']'), startBracket + 1)
                    : -1;
                if (startBracket != -1 && endBracket != -1 && endBracket > startBracket) {
                    parseTomlArrayItems(val.mid(startBracket + 1, endBracket - startBracket - 1), dest, true);
                } else if (startBracket != -1) {
                    parseTomlArrayItems(val.mid(startBracket + 1), dest, true);
                    activeContextArray = key;
                }
            } else if (key == "dolphin_top_level") {
                snap.dolphinTopLevel = (val == "true");
            } else if (key == "dolphin_flat_menu") {
                snap.dolphinFlatMenu = (val == "true");
            }
            updateTomlBracketDepth(line, bracketDepth);
            continue;
        }

        if (bracketDepth > 0) {
            updateTomlBracketDepth(line, bracketDepth);
            continue;
        }

        const int eqIdx = line.indexOf('=');
        if (eqIdx <= 0) {
            updateTomlBracketDepth(line, bracketDepth);
            continue;
        }
        const QString key = line.left(eqIdx).trimmed();
        const QString val = line.mid(eqIdx + 1).trimmed();
        updateTomlBracketDepth(line, bracketDepth);

        if (currentSection == "general") {
            if (key == "notification_enabled") {
                snap.notificationEnabled = (val == "true");
            } else if (key == "output_directory") {
                snap.outputDirectory = unquoteTomlString(val);
            } else if (key == "language") {
                QString parsed = unquoteTomlString(val);
                snap.language = parsed.isEmpty() ? QStringLiteral("auto") : parsed;
            } else if (key == "naming_mode") {
                QString parsed = unquoteTomlString(val).trimmed().toLower();
                snap.namingMode = (parsed == "append") ? QStringLiteral("append") : QStringLiteral("replace");
            } else if (key == "delete_original") {
                snap.deleteOriginal = (val == "true");
            } else if (key == "skip_same_ext") {
                snap.skipSameExt = (val == "true");
            } else if (key == "skip_if_larger") {
                snap.skipIfLarger = (val == "true");
            } else if (key == "discord_target_size") {
                const QString parsed = unquoteTomlString(val).trimmed();
                if (!parsed.isEmpty()) {
                    snap.discordTargetSize = parsed;
                }
            } else if (key == "auto_strip_metadata") {
                snap.autoStripMetadata = (val == "true");
            } else if (key == "larger_convert_policy") {
                snap.largerConvertPolicy = normalizeLargerConvertPolicy(unquoteTomlString(val));
            }
        } else if (currentSection == "image") {
            if (key == "quality") {
                bool ok = false;
                int q = val.toInt(&ok);
                if (ok && q >= 1 && q <= 100) snap.imageQuality = q;
            } else if (key == "lossless") {
                snap.imageLossless = (val == "true");
            }
        } else if (currentSection == "video") {
            if (key == "crf") {
                bool ok = false;
                int c = val.toInt(&ok);
                if (ok && c >= 0 && c <= 51) snap.videoCrf = c;
            } else if (key == "preset") {
                snap.videoPreset = unquoteTomlString(val);
            } else if (key == "lossless") {
                snap.videoLossless = (val == "true");
            } else if (key == "hwaccel") {
                snap.videoHwaccel = unquoteTomlString(val);
            }
        } else if (currentSection == "audio") {
            if (key == "bitrate") {
                snap.audioBitrate = unquoteTomlString(val);
            }
        } else if (currentSection == "document") {
            if (key == "pdf_dpi") {
                bool ok = false;
                int d = val.toInt(&ok);
                if (ok && d >= 1 && d <= 2400) snap.pdfDpi = d;
            }
        }
    }

    if (seenEnabledActions) {
        snap.enabledActions = parsedActions;
    }
    if (seenPinnedActions) {
        snap.pinnedActions = parsedPinned;
    }

    return true;
}


bool ConfigManager::saveFallbackFromSnapshot(const ConfigSnapshot &snap) {
    QString path = getConfigPath();
    QFileInfo fi(path);
    QDir().mkpath(fi.absolutePath());

    QStringList preservedTopLevelLines;
    QMap<QString, QStringList> preservedSectionExtras;
    QStringList preservedExtraSectionLines;

    QFile existingFile(path);
    if (existingFile.open(QIODevice::ReadOnly | QIODevice::Text)) {
        QTextStream in(&existingFile);
        QString curSec;
        int bracketDepth = 0;
        bool keepingUnknownKey = false;
        while (!in.atEnd()) {
            const QString line = in.readLine();
            const QString stripped = stripTomlComment(line);

            if (bracketDepth == 0) {
                keepingUnknownKey = false;
                QString newSec;
                if (parseTomlSectionHeader(stripped, newSec)) {
                    curSec = newSec;
                    if (!isKnownConfigSection(curSec)) {
                        preservedExtraSectionLines.append(line);
                    }
                    continue;
                }
            }

            if (curSec.isEmpty()) {
                preservedTopLevelLines.append(line);
                updateTomlBracketDepth(stripped, bracketDepth);
            } else if (!isKnownConfigSection(curSec)) {
                preservedExtraSectionLines.append(line);
                updateTomlBracketDepth(stripped, bracketDepth);
            } else if (bracketDepth > 0) {
                if (keepingUnknownKey) {
                    preservedSectionExtras[curSec].append(line);
                }
                updateTomlBracketDepth(stripped, bracketDepth);
            } else {
                if (!stripped.isEmpty()) {
                    const int eqIdx = stripped.indexOf(QLatin1Char('='));
                    if (eqIdx > 0) {
                        const QString key = stripped.left(eqIdx).trimmed();
                        if (!isKnownConfigKey(curSec, key)) {
                            keepingUnknownKey = true;
                            preservedSectionExtras[curSec].append(line);
                        }
                    } else {
                        preservedSectionExtras[curSec].append(line);
                    }
                }
                updateTomlBracketDepth(stripped, bracketDepth);
            }
        }
        existingFile.close();
    }

    const QString preservedTopLevel = joinTrimmedLines(preservedTopLevelLines);
    const QString preservedExtra = joinTrimmedLines(preservedExtraSectionLines);

    QSaveFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Text)) {
        return false;
    }

    QTextStream out(&file);

    auto writeSectionExtras = [&](const QString &sectionName) {
        const QString extras = joinTrimmedLines(preservedSectionExtras.value(sectionName));
        if (!extras.isEmpty()) {
            out << extras << "\n";
        }
    };

    if (!preservedTopLevel.isEmpty()) {
        out << preservedTopLevel << "\n\n";
    }

    out << "[general]\n";
    out << "notification_enabled = " << (snap.notificationEnabled ? "true" : "false") << "\n";
    if (!snap.outputDirectory.trimmed().isEmpty()) {
        out << "output_directory = \"" << escapeTomlString(snap.outputDirectory.trimmed()) << "\"\n";
    }
    if (!snap.language.trimmed().isEmpty() && snap.language != "auto") {
        out << "language = \"" << escapeTomlString(snap.language) << "\"\n";
    }
    out << "naming_mode = \"" << (snap.namingMode == "append" ? "append" : "replace") << "\"\n";
    out << "delete_original = " << (snap.deleteOriginal ? "true" : "false") << "\n";
    out << "skip_same_ext = " << (snap.skipSameExt ? "true" : "false") << "\n";
    out << "skip_if_larger = " << (snap.skipIfLarger ? "true" : "false") << "\n";
    const QString ds = snap.discordTargetSize.trimmed().isEmpty()
        ? QStringLiteral("10MB")
        : snap.discordTargetSize.trimmed();
    out << "discord_target_size = \"" << escapeTomlString(ds) << "\"\n";
    out << "auto_strip_metadata = " << (snap.autoStripMetadata ? "true" : "false") << "\n";
    out << "larger_convert_policy = \"" << normalizeLargerConvertPolicy(snap.largerConvertPolicy) << "\"\n";
    writeSectionExtras(QStringLiteral("general"));
    out << "\n";

    QStringList migratedEnabled;
    for (const QString &action : snap.enabledActions) {
        const QString m = migrateActionId(action);
        if (!m.isEmpty() && !migratedEnabled.contains(m)) migratedEnabled.append(m);
    }
    QStringList migratedPinned;
    for (const QString &action : snap.pinnedActions) {
        const QString m = migrateActionId(action);
        if (!m.isEmpty() && !migratedPinned.contains(m)) migratedPinned.append(m);
    }

    out << "[context_menu]\n";
    out << "dolphin_top_level = " << (snap.dolphinTopLevel ? "true" : "false") << "\n";
    out << "dolphin_flat_menu = " << (snap.dolphinFlatMenu ? "true" : "false") << "\n";
    out << "enabled_actions = [\n";
    for (int i = 0; i < migratedEnabled.size(); ++i) {
        out << "    \"" << escapeTomlString(migratedEnabled[i]) << "\""
            << (i + 1 < migratedEnabled.size() ? "," : "") << "\n";
    }
    out << "]\n";
    out << "pinned_actions = [\n";
    for (int i = 0; i < migratedPinned.size(); ++i) {
        out << "    \"" << escapeTomlString(migratedPinned[i]) << "\""
            << (i + 1 < migratedPinned.size() ? "," : "") << "\n";
    }
    out << "]\n";
    writeSectionExtras(QStringLiteral("context_menu"));
    out << "\n";

    out << "[image]\n";
    out << "quality = " << snap.imageQuality << "\n";
    out << "lossless = " << (snap.imageLossless ? "true" : "false") << "\n";
    writeSectionExtras(QStringLiteral("image"));
    out << "\n";

    out << "[video]\n";
    out << "crf = " << snap.videoCrf << "\n";
    out << "preset = \"" << escapeTomlString(snap.videoPreset) << "\"\n";
    out << "lossless = " << (snap.videoLossless ? "true" : "false") << "\n";
    out << "hwaccel = \"" << escapeTomlString(snap.videoHwaccel) << "\"\n";
    writeSectionExtras(QStringLiteral("video"));
    out << "\n";

    out << "[audio]\n";
    out << "bitrate = \"" << escapeTomlString(snap.audioBitrate) << "\"\n";
    writeSectionExtras(QStringLiteral("audio"));
    out << "\n";

    out << "[document]\n";
    out << "pdf_dpi = " << snap.pdfDpi << "\n";
    writeSectionExtras(QStringLiteral("document"));

    if (!preservedExtra.isEmpty()) {
        out << "\n" << preservedExtra << "\n";
    }

    out.flush();
    if (!file.commit()) {
        return false;
    }

    const QString program = findKonvertBinary();
    const bool started = QProcess::startDetached(program, QStringList() << "--sync-menu");
    if (!started) {
        qWarning("Konvert: context menu could not be synchronized (%s)", qPrintable(program));
    }
    return true;
}

void ConfigManager::syncContextMenu() {
    const QString program = findKonvertBinary();
    const bool started = QProcess::startDetached(program, QStringList() << "--sync-menu");
    if (!started) {
        qWarning("Konvert: context menu could not be synchronized (%s)", qPrintable(program));
    }
}
