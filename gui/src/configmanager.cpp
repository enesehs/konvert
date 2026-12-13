#include "configmanager.h"
#include <QFile>
#include <QFileInfo>
#include <QDir>
#include <QSaveFile>
#include <QTextStream>
#include <QStandardPaths>
#include <QProcess>
#include <QCoreApplication>
#include <QDebug>
#include <QEventLoop>
#include <QJsonObject>
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonValue>
#include <QMap>
#include <QPointer>
#include <QSharedPointer>
#include <QTimer>
#include <utility>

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

static QString migrateActionId(const QString &item) {
    const QString trimmed = item.trimmed();
    if (trimmed == QLatin1String("discord_8mb_video")) {
        return QStringLiteral("discord_20mb_video");
    }
    if (trimmed == QLatin1String("discord_8mb_photo")) {
        return QStringLiteral("discord_20mb_photo");
    }
    return trimmed;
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
        if (!cleaned.isEmpty()) {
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
            || key == QLatin1String("skip_if_larger");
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

struct ConfigManager::ConfigSnapshot {
    bool notificationEnabled = true;
    QString outputDirectory;
    QString language = QStringLiteral("auto");
    QString namingMode = QStringLiteral("replace");
    bool deleteOriginal = false;
    bool skipSameExt = false;
    bool skipIfLarger = true;
    QStringList enabledActions;
    bool dolphinTopLevel = true;
    bool dolphinFlatMenu = false;
    QStringList pinnedActions;
    int imageQuality = 85;
    bool imageLossless = false;
    int videoCrf = 23;
    QString videoPreset = QStringLiteral("medium");
    bool videoLossless = false;
    QString videoHwaccel = QStringLiteral("auto");
    QString audioBitrate = QStringLiteral("192k");
    int pdfDpi = 300;
};

namespace {
struct PendingSaveCallback {
    bool hasContext = false;
    QPointer<QObject> context;
    std::function<void(bool)> fn;
};
} // namespace

struct ConfigManager::AsyncSaveState {
    bool inFlight = false;
    bool hasPending = false;
    bool destroyed = false;
    QPointer<QProcess> activeProcess;
    QPointer<QTimer> activeTimer;
    ConfigSnapshot activeSnapshot;
    QList<PendingSaveCallback> activeCallbacks;
    ConfigSnapshot pendingSnapshot;
    QList<PendingSaveCallback> pendingCallbacks;
    QList<QPointer<QEventLoop>> waitLoops;
};

ConfigManager::ConfigManager()
    : m_asyncState(QSharedPointer<AsyncSaveState>::create())
{
    resetDefaults();
    load();
}

ConfigManager::~ConfigManager() {
    if (!m_asyncState) {
        return;
    }
    if (m_asyncState->inFlight) {
        flushAsyncSaves(2000);
    }
    m_asyncState->destroyed = true;
}

void ConfigManager::resetDefaults() {
    notificationEnabled = true;
    outputDirectory.clear();
    language = "auto";
    namingMode = "replace";
    deleteOriginal = false;
    skipSameExt = false;
    skipIfLarger = true;
    enabledActions = {
        "compress_photo", "web_opt", "strip_metadata", "resize_1080p", "merge_to_pdf",
        "to_webp", "to_jpg", "to_png", "to_jxl",
        "rotate_90", "rotate_270", "rotate_180", "flip_h", "flip_v",
        "compress_video", "strip_metadata_video", "extract_audio",
        "to_mp4", "to_webm", "to_mkv", "to_gif",
        "to_mp3", "to_opus", "to_flac", "to_wav",
        "compress_doc", "pdf_to_images", "split_pdf", "merge_pdfs",
        "docx_to_pdf", "docx_to_txt",
        "sub_to_txt"
    };
    dolphinTopLevel = true;
    dolphinFlatMenu = false;
    pinnedActions.clear();
    imageQuality = 85;
    imageLossless = false;
    videoCrf = 23;
    videoPreset = "medium";
    videoLossless = false;
    videoHwaccel = "auto";
    audioBitrate = "192k";
    pdfDpi = 300;
}

QString ConfigManager::getConfigPath() {
    QString configDir = QStandardPaths::writableLocation(QStandardPaths::ConfigLocation);
    return QDir(configDir).filePath("konvert/config.toml");
}

QString ConfigManager::findKonvertBinary() {
    const QString appDir = QCoreApplication::applicationDirPath();
    const QStringList candidates = {
        QDir(appDir).filePath("konvert"),
        QDir::homePath() + "/.local/bin/konvert",
        QStringLiteral("/usr/bin/konvert"),
        QDir(appDir).filePath("../../target/release/konvert"),
        QDir(appDir).filePath("../../target/debug/konvert")
    };
    for (const QString &candidate : candidates) {
        const QFileInfo info(candidate);
        if (info.exists() && info.isExecutable()) {
            return info.canonicalFilePath().isEmpty() ? info.absoluteFilePath() : info.canonicalFilePath();
        }
    }
    const QString inPath = QStandardPaths::findExecutable("konvert");
    return inPath.isEmpty() ? QStringLiteral("konvert") : inPath;
}

bool ConfigManager::applyFromJsonBytes(const QByteArray &jsonBytes) {
    QJsonParseError parseErr;
    QJsonDocument doc = QJsonDocument::fromJson(jsonBytes, &parseErr);
    if (parseErr.error != QJsonParseError::NoError || !doc.isObject()) {
        return false;
    }

    const QJsonObject root = doc.object();
    if (root.contains("general") && root.value("general").isObject()) {
        const QJsonObject g = root.value("general").toObject();
        if (g.contains("notification_enabled")) {
            notificationEnabled = g.value("notification_enabled").toBool(notificationEnabled);
        }
        const QJsonValue outVal = g.value("output_directory");
        outputDirectory = (outVal.isNull() || outVal.isUndefined()) ? QString() : outVal.toString();
        const QJsonValue langVal = g.value("language");
        const QString parsedLang = (langVal.isNull() || langVal.isUndefined()) ? QString() : langVal.toString().trimmed();
        language = parsedLang.isEmpty() ? QStringLiteral("auto") : parsedLang;
        const QJsonValue namingVal = g.value("naming_mode");
        const QString parsedNaming = (namingVal.isNull() || namingVal.isUndefined()) ? QString() : namingVal.toString().trimmed().toLower();
        namingMode = (parsedNaming == "append") ? QStringLiteral("append") : QStringLiteral("replace");
        if (g.contains("delete_original")) {
            deleteOriginal = g.value("delete_original").toBool(deleteOriginal);
        }
        if (g.contains("skip_same_ext")) {
            skipSameExt = g.value("skip_same_ext").toBool(skipSameExt);
        }
        if (g.contains("skip_if_larger")) {
            skipIfLarger = g.value("skip_if_larger").toBool(skipIfLarger);
        }
    }

    if (root.contains("context_menu") && root.value("context_menu").isObject()) {
        const QJsonObject ctx = root.value("context_menu").toObject();
        if (ctx.contains("enabled_actions") && ctx.value("enabled_actions").isArray()) {
            QStringList list;
            for (const QJsonValue &v : ctx.value("enabled_actions").toArray()) {
                const QString item = migrateActionId(v.toString());
                if (!item.isEmpty()) {
                    list.append(item);
                }
            }
            enabledActions = list;
        }
        if (ctx.contains("dolphin_top_level")) {
            dolphinTopLevel = ctx.value("dolphin_top_level").toBool(dolphinTopLevel);
        }
        if (ctx.contains("dolphin_flat_menu")) {
            dolphinFlatMenu = ctx.value("dolphin_flat_menu").toBool(dolphinFlatMenu);
        }
        if (ctx.contains("pinned_actions") && ctx.value("pinned_actions").isArray()) {
            QStringList list;
            for (const QJsonValue &v : ctx.value("pinned_actions").toArray()) {
                const QString item = migrateActionId(v.toString());
                if (!item.isEmpty()) {
                    list.append(item);
                }
            }
            pinnedActions = list;
        }
    }

    if (root.contains("image") && root.value("image").isObject()) {
        const QJsonObject img = root.value("image").toObject();
        if (img.contains("quality")) imageQuality = img.value("quality").toInt(imageQuality);
        if (img.contains("lossless")) imageLossless = img.value("lossless").toBool(imageLossless);
    }

    if (root.contains("video") && root.value("video").isObject()) {
        const QJsonObject vid = root.value("video").toObject();
        if (vid.contains("crf")) videoCrf = vid.value("crf").toInt(videoCrf);
        if (vid.contains("preset")) videoPreset = vid.value("preset").toString(videoPreset);
        if (vid.contains("lossless")) videoLossless = vid.value("lossless").toBool(videoLossless);
        if (vid.contains("hwaccel")) videoHwaccel = vid.value("hwaccel").toString(videoHwaccel);
    }

    if (root.contains("audio") && root.value("audio").isObject()) {
        const QJsonObject aud = root.value("audio").toObject();
        if (aud.contains("bitrate")) audioBitrate = aud.value("bitrate").toString(audioBitrate);
    }

    if (root.contains("document") && root.value("document").isObject()) {
        const QJsonObject d = root.value("document").toObject();
        if (d.contains("pdf_dpi")) pdfDpi = d.value("pdf_dpi").toInt(pdfDpi);
    }

    return true;
}

bool ConfigManager::load() {
    resetDefaults();

    // 1. Öncelikli Tek Gerçeklik Kaynağı (SSoT): Rust CLI --dump-config-json
    QProcess dumpProc;
    dumpProc.start(findKonvertBinary(), {"--dump-config-json"});
    if (dumpProc.waitForFinished(2500)
        && dumpProc.exitStatus() == QProcess::NormalExit
        && dumpProc.exitCode() == 0
        && applyFromJsonBytes(dumpProc.readAllStandardOutput()))
    {
        return true;
    }

    // 2. Acil durum yedeği: sertleştirilmiş TOML okuyucu
    QString path = getConfigPath();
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
                dolphinTopLevel = (val == "true");
            } else if (key == "dolphin_flat_menu") {
                dolphinFlatMenu = (val == "true");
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
                notificationEnabled = (val == "true");
            } else if (key == "output_directory") {
                outputDirectory = unquoteTomlString(val);
            } else if (key == "language") {
                QString parsed = unquoteTomlString(val);
                language = parsed.isEmpty() ? QStringLiteral("auto") : parsed;
            } else if (key == "naming_mode") {
                QString parsed = unquoteTomlString(val).trimmed().toLower();
                namingMode = (parsed == "append") ? QStringLiteral("append") : QStringLiteral("replace");
            } else if (key == "delete_original") {
                deleteOriginal = (val == "true");
            } else if (key == "skip_same_ext") {
                skipSameExt = (val == "true");
            } else if (key == "skip_if_larger") {
                skipIfLarger = (val == "true");
            }
        } else if (currentSection == "image") {
            if (key == "quality") {
                bool ok = false;
                int q = val.toInt(&ok);
                if (ok && q >= 1 && q <= 100) imageQuality = q;
            } else if (key == "lossless") {
                imageLossless = (val == "true");
            }
        } else if (currentSection == "video") {
            if (key == "crf") {
                bool ok = false;
                int c = val.toInt(&ok);
                if (ok && c >= 0 && c <= 51) videoCrf = c;
            } else if (key == "preset") {
                videoPreset = unquoteTomlString(val);
            } else if (key == "lossless") {
                videoLossless = (val == "true");
            } else if (key == "hwaccel") {
                videoHwaccel = unquoteTomlString(val);
            }
        } else if (currentSection == "audio") {
            if (key == "bitrate") {
                audioBitrate = unquoteTomlString(val);
            }
        } else if (currentSection == "document") {
            if (key == "pdf_dpi") {
                bool ok = false;
                int d = val.toInt(&ok);
                if (ok && d >= 1 && d <= 2400) pdfDpi = d;
            }
        }
    }

    if (seenEnabledActions) {
        enabledActions = parsedActions;
    }
    if (seenPinnedActions) {
        pinnedActions = parsedPinned;
    }

    return true;
}

ConfigManager::ConfigSnapshot ConfigManager::captureSnapshot() const {
    ConfigSnapshot snap;
    snap.notificationEnabled = notificationEnabled;
    snap.outputDirectory = outputDirectory;
    snap.language = language;
    snap.namingMode = namingMode;
    snap.deleteOriginal = deleteOriginal;
    snap.skipSameExt = skipSameExt;
    snap.skipIfLarger = skipIfLarger;
    snap.enabledActions = enabledActions;
    snap.dolphinTopLevel = dolphinTopLevel;
    snap.dolphinFlatMenu = dolphinFlatMenu;
    snap.pinnedActions = pinnedActions;
    snap.imageQuality = imageQuality;
    snap.imageLossless = imageLossless;
    snap.videoCrf = videoCrf;
    snap.videoPreset = videoPreset;
    snap.videoLossless = videoLossless;
    snap.videoHwaccel = videoHwaccel;
    snap.audioBitrate = audioBitrate;
    snap.pdfDpi = pdfDpi;
    return snap;
}

QByteArray ConfigManager::buildConfigJsonFromSnapshot(const ConfigSnapshot &snap) {
    QJsonObject root;

    QJsonObject general;
    general["notification_enabled"] = snap.notificationEnabled;
    if (snap.outputDirectory.trimmed().isEmpty()) {
        general["output_directory"] = QJsonValue::Null;
    } else {
        general["output_directory"] = snap.outputDirectory.trimmed();
    }
    if (snap.language.trimmed().isEmpty() || snap.language == "auto") {
        general["language"] = QJsonValue::Null;
    } else {
        general["language"] = snap.language;
    }
    general["naming_mode"] = (snap.namingMode == "append") ? QStringLiteral("append") : QStringLiteral("replace");
    general["delete_original"] = snap.deleteOriginal;
    general["skip_same_ext"] = snap.skipSameExt;
    general["skip_if_larger"] = snap.skipIfLarger;
    root["general"] = general;

    QJsonObject contextMenu;
    QJsonArray actions;
    for (const QString &action : snap.enabledActions) {
        const QString migrated = migrateActionId(action);
        if (!migrated.isEmpty()) {
            actions.append(migrated);
        }
    }
    contextMenu["enabled_actions"] = actions;
    contextMenu["dolphin_top_level"] = snap.dolphinTopLevel;
    contextMenu["dolphin_flat_menu"] = snap.dolphinFlatMenu;
    QJsonArray pinned;
    for (const QString &action : snap.pinnedActions) {
        const QString migrated = migrateActionId(action);
        if (!migrated.isEmpty()) {
            pinned.append(migrated);
        }
    }
    contextMenu["pinned_actions"] = pinned;
    root["context_menu"] = contextMenu;

    QJsonObject image;
    image["quality"] = snap.imageQuality;
    image["lossless"] = snap.imageLossless;
    root["image"] = image;

    QJsonObject video;
    video["crf"] = snap.videoCrf;
    video["preset"] = snap.videoPreset;
    video["lossless"] = snap.videoLossless;
    video["hwaccel"] = snap.videoHwaccel;
    root["video"] = video;

    QJsonObject audio;
    audio["bitrate"] = snap.audioBitrate;
    root["audio"] = audio;

    QJsonObject document;
    document["pdf_dpi"] = snap.pdfDpi;
    root["document"] = document;

    return QJsonDocument(root).toJson(QJsonDocument::Compact);
}

QByteArray ConfigManager::buildConfigJson() const {
    return buildConfigJsonFromSnapshot(captureSnapshot());
}

bool ConfigManager::save() {
    if (isSaveInFlight()) {
        flushAsyncSaves(5000);
    }
    const ConfigSnapshot snap = captureSnapshot();
    const QByteArray jsonBytes = buildConfigJsonFromSnapshot(snap);
    QProcess process;
    process.start(findKonvertBinary(), QStringList() << "--save-config-json" << "-");
    if (process.waitForStarted(2000)) {
        process.write(jsonBytes);
        process.closeWriteChannel();
        if (process.waitForFinished(5000) && process.exitStatus() == QProcess::NormalExit && process.exitCode() == 0) {
            return true;
        }
    }
    return saveFallbackFromSnapshot(snap);
}

bool ConfigManager::isSaveInFlight() const {
    return m_asyncState && m_asyncState->inFlight;
}

void ConfigManager::startAsyncProcess(const QSharedPointer<AsyncSaveState> &state) {
    if (!state) {
        return;
    }

    auto *process = new QProcess();
    auto *timeoutTimer = new QTimer();
    timeoutTimer->setSingleShot(true);

    state->activeProcess = process;
    state->activeTimer = timeoutTimer;

    const ConfigSnapshot snapCopy = state->activeSnapshot;
    const QByteArray jsonBytes = buildConfigJsonFromSnapshot(snapCopy);
    auto settled = QSharedPointer<bool>::create(false);
    auto wroteStdin = QSharedPointer<bool>::create(false);

    auto finishAttempt = [state, process, timeoutTimer, settled](bool result) {
        timeoutTimer->stop();
        timeoutTimer->deleteLater();
        if (state->activeProcess == process) {
            state->activeProcess.clear();
        }
        if (state->activeTimer == timeoutTimer) {
            state->activeTimer.clear();
        }
        if (process->state() == QProcess::NotRunning) {
            process->deleteLater();
        } else {
            QObject::connect(process, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
                             process, &QObject::deleteLater);
        }

        const QList<PendingSaveCallback> cbs = state->activeCallbacks;
        state->activeCallbacks.clear();

        if (!state->destroyed && state->hasPending) {
            state->activeSnapshot = state->pendingSnapshot;
            state->activeCallbacks = state->pendingCallbacks;
            state->hasPending = false;
            state->pendingCallbacks.clear();
            startAsyncProcess(state);
        } else {
            state->inFlight = false;
        }

        for (const PendingSaveCallback &cb : cbs) {
            if (cb.fn && (!cb.hasContext || !cb.context.isNull())) {
                cb.fn(result);
            }
        }

        if (!state->inFlight) {
            for (const QPointer<QEventLoop> &loop : state->waitLoops) {
                if (loop && loop->isRunning()) {
                    loop->quit();
                }
            }
        }
    };

    QObject::connect(process, &QProcess::started, process,
        [process, timeoutTimer, jsonBytes, settled, wroteStdin]() {
            if (*settled || *wroteStdin) return;
            *wroteStdin = true;
            timeoutTimer->start(10000);
            process->write(jsonBytes);
            process->closeWriteChannel();
        });

    QObject::connect(process, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), process,
        [settled, snapCopy, finishAttempt](int exitCode, QProcess::ExitStatus exitStatus) {
            if (*settled) return;
            *settled = true;
            const bool cliOk = (exitStatus == QProcess::NormalExit && exitCode == 0);
            const bool result = cliOk ? true : saveFallbackFromSnapshot(snapCopy);
            finishAttempt(result);
        });

    QObject::connect(process, &QProcess::errorOccurred, process,
        [process, settled, snapCopy, finishAttempt](QProcess::ProcessError err) {
            if (*settled) return;
            if (err != QProcess::FailedToStart && process->state() != QProcess::NotRunning) {
                return;
            }
            *settled = true;
            const bool result = saveFallbackFromSnapshot(snapCopy);
            finishAttempt(result);
        });

    QObject::connect(timeoutTimer, &QTimer::timeout, timeoutTimer,
        [process, settled, snapCopy, finishAttempt]() {
            if (*settled) return;
            *settled = true;
            if (process->state() != QProcess::NotRunning) {
                QObject::connect(process, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
                                 process, &QObject::deleteLater);
                process->kill();
            }
            const bool result = saveFallbackFromSnapshot(snapCopy);
            finishAttempt(result);
        });

    timeoutTimer->start(5000);
    process->start(findKonvertBinary(), QStringList() << "--save-config-json" << "-");
}

void ConfigManager::saveAsync(QObject *context, std::function<void(bool)> callback) {
    if (!m_asyncState) {
        m_asyncState = QSharedPointer<AsyncSaveState>::create();
    }

    const ConfigSnapshot snap = captureSnapshot();
    PendingSaveCallback cbEntry;
    cbEntry.hasContext = (context != nullptr);
    cbEntry.context = context;
    cbEntry.fn = std::move(callback);

    if (!QCoreApplication::instance()) {
        const bool ok = saveFallbackFromSnapshot(snap);
        if (cbEntry.fn && (!cbEntry.hasContext || !cbEntry.context.isNull())) {
            cbEntry.fn(ok);
        }
        return;
    }

    if (m_asyncState->inFlight) {
        m_asyncState->hasPending = true;
        m_asyncState->pendingSnapshot = snap;
        m_asyncState->pendingCallbacks.append(std::move(cbEntry));
        return;
    }

    m_asyncState->inFlight = true;
    m_asyncState->activeSnapshot = snap;
    m_asyncState->activeCallbacks.clear();
    m_asyncState->activeCallbacks.append(std::move(cbEntry));
    startAsyncProcess(m_asyncState);
}

bool ConfigManager::flushAsyncSaves(int timeoutMs) {
    if (!m_asyncState || !m_asyncState->inFlight) {
        return true;
    }
    if (!QCoreApplication::instance()) {
        return false;
    }

    QEventLoop loop;
    QPointer<QEventLoop> loopPtr(&loop);
    m_asyncState->waitLoops.append(loopPtr);

    QTimer timer;
    timer.setSingleShot(true);
    bool timedOut = false;
    if (timeoutMs >= 0) {
        QObject::connect(&timer, &QTimer::timeout, &loop, [&]() {
            timedOut = true;
            loop.quit();
        });
        timer.start(timeoutMs);
    }

    if (m_asyncState->inFlight) {
        loop.exec(QEventLoop::ExcludeUserInputEvents);
    }

    m_asyncState->waitLoops.removeAll(loopPtr);

    if (timedOut && m_asyncState->inFlight) {
        const ConfigSnapshot latestSnap = m_asyncState->hasPending
            ? m_asyncState->pendingSnapshot
            : m_asyncState->activeSnapshot;
        QList<PendingSaveCallback> allCallbacks = m_asyncState->activeCallbacks;
        allCallbacks.append(m_asyncState->pendingCallbacks);

        m_asyncState->activeCallbacks.clear();
        m_asyncState->pendingCallbacks.clear();
        m_asyncState->hasPending = false;
        m_asyncState->inFlight = false;

        if (m_asyncState->activeTimer) {
            m_asyncState->activeTimer->stop();
            m_asyncState->activeTimer->deleteLater();
            m_asyncState->activeTimer.clear();
        }
        if (m_asyncState->activeProcess) {
            QProcess *proc = m_asyncState->activeProcess;
            m_asyncState->activeProcess.clear();
            proc->disconnect();
            if (proc->state() != QProcess::NotRunning) {
                QObject::connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
                                 proc, &QObject::deleteLater);
                proc->kill();
                proc->waitForFinished(500);
            }
            if (proc->state() == QProcess::NotRunning) {
                proc->deleteLater();
            }
        }

        const bool fallbackOk = saveFallbackFromSnapshot(latestSnap);
        for (const PendingSaveCallback &cb : allCallbacks) {
            if (cb.fn && (!cb.hasContext || !cb.context.isNull())) {
                cb.fn(fallbackOk);
            }
        }
        return false;
    }

    return !m_asyncState->inFlight;
}

bool ConfigManager::saveFallback() {
    return saveFallbackFromSnapshot(captureSnapshot());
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
    writeSectionExtras(QStringLiteral("general"));
    out << "\n";

    QStringList migratedEnabled;
    for (const QString &action : snap.enabledActions) {
        const QString m = migrateActionId(action);
        if (!m.isEmpty()) migratedEnabled.append(m);
    }
    QStringList migratedPinned;
    for (const QString &action : snap.pinnedActions) {
        const QString m = migrateActionId(action);
        if (!m.isEmpty()) migratedPinned.append(m);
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
