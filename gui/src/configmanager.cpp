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
    if (trimmed == QLatin1String("discord_8mb_video") || trimmed == QLatin1String("discord_20mb_video")) {
        return QStringLiteral("discord_video");
    }
    if (trimmed == QLatin1String("discord_8mb_photo") || trimmed == QLatin1String("discord_20mb_photo")) {
        return QStringLiteral("discord_photo");
    }
    return trimmed;
}

static QString normalizeLargerConvertPolicy(const QString &raw) {
    const QString trimmed = raw.trimmed().toLower();
    if (trimmed == QLatin1String("keep")) {
        return QStringLiteral("keep");
    }
    if (trimmed == QLatin1String("skip")) {
        return QStringLiteral("skip");
    }
    return QStringLiteral("ask");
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

struct ConfigManager::ConfigSnapshot {
    bool notificationEnabled = true;
    QString outputDirectory;
    QString language = QStringLiteral("auto");
    QString namingMode = QStringLiteral("replace");
    bool deleteOriginal = false;
    bool skipSameExt = false;
    bool skipIfLarger = true;
    QString discordTargetSize = QStringLiteral("10MB");
    bool autoStripMetadata = false;
    QString largerConvertPolicy = QStringLiteral("ask");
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

struct ConfigManager::AsyncLoadState {
    bool inFlight = false;
    bool destroyed = false;
    quint64 generation = 0;
    ConfigManager *owner = nullptr;
    QPointer<QProcess> activeProcess;
    QPointer<QTimer> activeTimer;
};

ConfigManager::ConfigManager()
    : m_asyncState(QSharedPointer<AsyncSaveState>::create())
    , m_loadState(QSharedPointer<AsyncLoadState>::create())
{
    m_loadState->owner = this;
    resetDefaults();
    load();
}

ConfigManager::~ConfigManager() {
    if (m_loadState) {
        m_loadState->destroyed = true;
        m_loadState->owner = nullptr;
        if (m_loadState->activeTimer) {
            m_loadState->activeTimer->stop();
            m_loadState->activeTimer->deleteLater();
            m_loadState->activeTimer.clear();
        }
        if (m_loadState->activeProcess) {
            QProcess *proc = m_loadState->activeProcess;
            m_loadState->activeProcess.clear();
            proc->disconnect();
            if (proc->state() != QProcess::NotRunning) {
                proc->kill();
                proc->waitForFinished(500);
            }
            proc->deleteLater();
        }
        m_loadState->inFlight = false;
    }
    if (!m_asyncState) {
        return;
    }
    if (m_asyncState->inFlight) {
        flushAsyncSaves(2000);
    }
    m_asyncState->destroyed = true;
}

ConfigManager::ConfigSnapshot ConfigManager::defaultSnapshot() {
    ConfigSnapshot snap;
    snap.notificationEnabled = true;
    snap.outputDirectory.clear();
    snap.language = QStringLiteral("auto");
    snap.namingMode = QStringLiteral("replace");
    snap.deleteOriginal = false;
    snap.skipSameExt = false;
    snap.skipIfLarger = true;
    snap.discordTargetSize = QStringLiteral("10MB");
    snap.autoStripMetadata = false;
    snap.largerConvertPolicy = QStringLiteral("ask");
    snap.enabledActions = {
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
    snap.dolphinTopLevel = true;
    snap.dolphinFlatMenu = false;
    snap.pinnedActions.clear();
    snap.imageQuality = 85;
    snap.imageLossless = false;
    snap.videoCrf = 23;
    snap.videoPreset = QStringLiteral("medium");
    snap.videoLossless = false;
    snap.videoHwaccel = QStringLiteral("auto");
    snap.audioBitrate = QStringLiteral("192k");
    snap.pdfDpi = 300;
    return snap;
}

void ConfigManager::applySnapshot(const ConfigSnapshot &snap) {
    notificationEnabled = snap.notificationEnabled;
    outputDirectory = snap.outputDirectory;
    language = snap.language;
    namingMode = snap.namingMode;
    deleteOriginal = snap.deleteOriginal;
    skipSameExt = snap.skipSameExt;
    skipIfLarger = snap.skipIfLarger;
    discordTargetSize = snap.discordTargetSize;
    autoStripMetadata = snap.autoStripMetadata;
    largerConvertPolicy = snap.largerConvertPolicy;
    enabledActions = snap.enabledActions;
    dolphinTopLevel = snap.dolphinTopLevel;
    dolphinFlatMenu = snap.dolphinFlatMenu;
    pinnedActions = snap.pinnedActions;
    imageQuality = snap.imageQuality;
    imageLossless = snap.imageLossless;
    videoCrf = snap.videoCrf;
    videoPreset = snap.videoPreset;
    videoLossless = snap.videoLossless;
    videoHwaccel = snap.videoHwaccel;
    audioBitrate = snap.audioBitrate;
    pdfDpi = snap.pdfDpi;
}

void ConfigManager::resetDefaults() {
    if (m_loadState) {
        ++m_loadState->generation;
    }
    applySnapshot(defaultSnapshot());
}

QString ConfigManager::getConfigPath() {
    QString configDir = QStandardPaths::writableLocation(QStandardPaths::ConfigLocation);
    return QDir(configDir).filePath("konvert/config.toml");
}

QString ConfigManager::findKonvertBinary() {
    const QString appDir = QCoreApplication::instance() ? QCoreApplication::applicationDirPath() : QString();
    QStringList candidates;
    if (!appDir.isEmpty()) {
        candidates << QDir(appDir).filePath("konvert");
    }
    candidates << (QDir::homePath() + "/.local/bin/konvert")
               << QStringLiteral("/usr/local/bin/konvert")
               << QStringLiteral("/usr/bin/konvert");
    if (!appDir.isEmpty()) {
        candidates << QDir(appDir).filePath("../../target/release/konvert")
                   << QDir(appDir).filePath("../../target/debug/konvert");
    }
    for (const QString &candidate : candidates) {
        const QFileInfo info(candidate);
        if (info.exists() && info.isFile() && info.isExecutable()) {
            return info.canonicalFilePath().isEmpty() ? info.absoluteFilePath() : info.canonicalFilePath();
        }
    }
    const QString inPath = QStandardPaths::findExecutable("konvert");
    return inPath.isEmpty() ? QStringLiteral("konvert") : inPath;
}

bool ConfigManager::applyJsonBytesToSnapshot(const QByteArray &jsonBytes, ConfigSnapshot &snap) {
    QJsonParseError parseErr;
    QJsonDocument doc = QJsonDocument::fromJson(jsonBytes, &parseErr);
    if (parseErr.error != QJsonParseError::NoError || !doc.isObject()) {
        return false;
    }

    const QJsonObject root = doc.object();
    if (root.contains("general") && root.value("general").isObject()) {
        const QJsonObject g = root.value("general").toObject();
        if (g.contains("notification_enabled")) {
            snap.notificationEnabled = g.value("notification_enabled").toBool(snap.notificationEnabled);
        }
        const QJsonValue outVal = g.value("output_directory");
        snap.outputDirectory = (outVal.isNull() || outVal.isUndefined()) ? QString() : outVal.toString();
        const QJsonValue langVal = g.value("language");
        const QString parsedLang = (langVal.isNull() || langVal.isUndefined()) ? QString() : langVal.toString().trimmed();
        snap.language = parsedLang.isEmpty() ? QStringLiteral("auto") : parsedLang;
        const QJsonValue namingVal = g.value("naming_mode");
        const QString parsedNaming = (namingVal.isNull() || namingVal.isUndefined()) ? QString() : namingVal.toString().trimmed().toLower();
        snap.namingMode = (parsedNaming == "append") ? QStringLiteral("append") : QStringLiteral("replace");
        if (g.contains("delete_original")) {
            snap.deleteOriginal = g.value("delete_original").toBool(snap.deleteOriginal);
        }
        if (g.contains("skip_same_ext")) {
            snap.skipSameExt = g.value("skip_same_ext").toBool(snap.skipSameExt);
        }
        if (g.contains("skip_if_larger")) {
            snap.skipIfLarger = g.value("skip_if_larger").toBool(snap.skipIfLarger);
        }
        if (g.contains("discord_target_size")) {
            const QJsonValue dsVal = g.value("discord_target_size");
            const QString parsedDs = (dsVal.isNull() || dsVal.isUndefined()) ? QString() : dsVal.toString().trimmed();
            if (!parsedDs.isEmpty()) {
                snap.discordTargetSize = parsedDs;
            }
        }
        if (g.contains("auto_strip_metadata")) {
            snap.autoStripMetadata = g.value("auto_strip_metadata").toBool(snap.autoStripMetadata);
        }
        if (g.contains("larger_convert_policy")) {
            const QJsonValue lcpVal = g.value("larger_convert_policy");
            const QString parsedLcp = (lcpVal.isNull() || lcpVal.isUndefined()) ? QString() : lcpVal.toString();
            snap.largerConvertPolicy = normalizeLargerConvertPolicy(parsedLcp);
        }
    }

    if (root.contains("context_menu") && root.value("context_menu").isObject()) {
        const QJsonObject ctx = root.value("context_menu").toObject();
        if (ctx.contains("enabled_actions") && ctx.value("enabled_actions").isArray()) {
            QStringList list;
            for (const QJsonValue &v : ctx.value("enabled_actions").toArray()) {
                const QString item = migrateActionId(v.toString());
                if (!item.isEmpty() && !list.contains(item)) {
                    list.append(item);
                }
            }
            snap.enabledActions = list;
        }
        if (ctx.contains("dolphin_top_level")) {
            snap.dolphinTopLevel = ctx.value("dolphin_top_level").toBool(snap.dolphinTopLevel);
        }
        if (ctx.contains("dolphin_flat_menu")) {
            snap.dolphinFlatMenu = ctx.value("dolphin_flat_menu").toBool(snap.dolphinFlatMenu);
        }
        if (ctx.contains("pinned_actions") && ctx.value("pinned_actions").isArray()) {
            QStringList list;
            for (const QJsonValue &v : ctx.value("pinned_actions").toArray()) {
                const QString item = migrateActionId(v.toString());
                if (!item.isEmpty() && !list.contains(item)) {
                    list.append(item);
                }
            }
            snap.pinnedActions = list;
        }
    }

    if (root.contains("image") && root.value("image").isObject()) {
        const QJsonObject img = root.value("image").toObject();
        if (img.contains("quality")) snap.imageQuality = img.value("quality").toInt(snap.imageQuality);
        if (img.contains("lossless")) snap.imageLossless = img.value("lossless").toBool(snap.imageLossless);
    }

    if (root.contains("video") && root.value("video").isObject()) {
        const QJsonObject vid = root.value("video").toObject();
        if (vid.contains("crf")) snap.videoCrf = vid.value("crf").toInt(snap.videoCrf);
        if (vid.contains("preset")) snap.videoPreset = vid.value("preset").toString(snap.videoPreset);
        if (vid.contains("lossless")) snap.videoLossless = vid.value("lossless").toBool(snap.videoLossless);
        if (vid.contains("hwaccel")) snap.videoHwaccel = vid.value("hwaccel").toString(snap.videoHwaccel);
    }

    if (root.contains("audio") && root.value("audio").isObject()) {
        const QJsonObject aud = root.value("audio").toObject();
        if (aud.contains("bitrate")) snap.audioBitrate = aud.value("bitrate").toString(snap.audioBitrate);
    }

    if (root.contains("document") && root.value("document").isObject()) {
        const QJsonObject d = root.value("document").toObject();
        if (d.contains("pdf_dpi")) snap.pdfDpi = d.value("pdf_dpi").toInt(snap.pdfDpi);
    }

    return true;
}

bool ConfigManager::applyFromJsonBytes(const QByteArray &jsonBytes) {
    ConfigSnapshot snap = captureSnapshot();
    if (!applyJsonBytesToSnapshot(jsonBytes, snap)) {
        return false;
    }
    applySnapshot(snap);
    return true;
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

bool ConfigManager::load() {
    resetDefaults();
    ConfigSnapshot snap = defaultSnapshot();

    // 1. Öncelikli Tek Gerçeklik Kaynağı (SSoT): Rust CLI --dump-config-json
    QProcess dumpProc;
    dumpProc.start(findKonvertBinary(), {"--dump-config-json"});
    if (dumpProc.waitForFinished(2500)
        && dumpProc.exitStatus() == QProcess::NormalExit
        && dumpProc.exitCode() == 0
        && applyJsonBytesToSnapshot(dumpProc.readAllStandardOutput(), snap))
    {
        applySnapshot(snap);
        return true;
    }

    // 2. Acil durum yedeği: sertleştirilmiş TOML okuyucu
    if (!loadFallbackToSnapshot(getConfigPath(), snap)) {
        return false;
    }
    applySnapshot(snap);
    return true;
}

bool ConfigManager::isLoadInFlight() const {
    return m_loadState && m_loadState->inFlight;
}

void ConfigManager::loadAsync(QObject *context, std::function<void(bool)> callback) {
    if (!m_loadState) {
        m_loadState = QSharedPointer<AsyncLoadState>::create();
        m_loadState->owner = this;
    }

    const quint64 gen = ++m_loadState->generation;
    if (m_loadState->activeTimer) {
        m_loadState->activeTimer->stop();
        m_loadState->activeTimer->deleteLater();
        m_loadState->activeTimer.clear();
    }
    if (m_loadState->activeProcess) {
        QProcess *prevProc = m_loadState->activeProcess;
        m_loadState->activeProcess.clear();
        prevProc->disconnect();
        if (prevProc->state() != QProcess::NotRunning) {
            QObject::connect(prevProc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
                             prevProc, &QObject::deleteLater);
            prevProc->kill();
        } else {
            prevProc->deleteLater();
        }
    }

    const bool hasContext = (context != nullptr);
    QPointer<QObject> contextPtr(context);

    if (!QCoreApplication::instance()) {
        ConfigSnapshot snap = defaultSnapshot();
        const bool ok = loadFallbackToSnapshot(getConfigPath(), snap);
        if (ok) {
            applySnapshot(snap);
        }
        m_loadState->inFlight = false;
        if (callback && (!hasContext || !contextPtr.isNull())) {
            callback(ok);
        }
        return;
    }

    const QSharedPointer<AsyncLoadState> state = m_loadState;
    state->inFlight = true;

    auto *proc = new QProcess();
    auto *timeoutTimer = new QTimer();
    timeoutTimer->setSingleShot(true);
    state->activeProcess = proc;
    state->activeTimer = timeoutTimer;

    auto settled = QSharedPointer<bool>::create(false);
    const QString configPath = getConfigPath();

    auto finalize = [state, proc, timeoutTimer, gen, hasContext, contextPtr, callback = std::move(callback)](bool ok, const ConfigSnapshot &snap) {
        timeoutTimer->stop();
        timeoutTimer->deleteLater();
        if (state->activeProcess == proc) {
            state->activeProcess.clear();
        }
        if (state->activeTimer == timeoutTimer) {
            state->activeTimer.clear();
        }
        if (proc->state() == QProcess::NotRunning) {
            proc->deleteLater();
        } else {
            QObject::connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
                             proc, &QObject::deleteLater);
        }

        if (state->destroyed || !state->owner || gen != state->generation) {
            return;
        }
        state->inFlight = false;
        if (state->owner->isSaveInFlight()) {
            return;
        }
        state->owner->applySnapshot(snap);
        if (callback && (!hasContext || !contextPtr.isNull())) {
            callback(ok);
        }
    };

    QObject::connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), proc,
        [proc, settled, configPath, finalize](int exitCode, QProcess::ExitStatus exitStatus) {
            if (*settled) return;
            *settled = true;
            ConfigSnapshot snap = defaultSnapshot();
            bool ok = (exitStatus == QProcess::NormalExit && exitCode == 0 &&
                       applyJsonBytesToSnapshot(proc->readAllStandardOutput(), snap));
            if (!ok) {
                ok = loadFallbackToSnapshot(configPath, snap);
            }
            finalize(ok, snap);
        });

    QObject::connect(proc, &QProcess::errorOccurred, proc,
        [proc, settled, configPath, finalize](QProcess::ProcessError err) {
            if (*settled) return;
            if (err != QProcess::FailedToStart && proc->state() != QProcess::NotRunning) {
                return;
            }
            *settled = true;
            ConfigSnapshot snap = defaultSnapshot();
            const bool ok = loadFallbackToSnapshot(configPath, snap);
            finalize(ok, snap);
        });

    QObject::connect(timeoutTimer, &QTimer::timeout, timeoutTimer,
        [proc, settled, configPath, finalize]() {
            if (*settled) return;
            *settled = true;
            if (proc->state() != QProcess::NotRunning) {
                QObject::connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
                                 proc, &QObject::deleteLater);
                proc->kill();
            }
            ConfigSnapshot snap = defaultSnapshot();
            const bool ok = loadFallbackToSnapshot(configPath, snap);
            finalize(ok, snap);
        });

    timeoutTimer->start(2500);
    proc->start(findKonvertBinary(), {QStringLiteral("--dump-config-json")});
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
    snap.discordTargetSize = discordTargetSize;
    snap.autoStripMetadata = autoStripMetadata;
    snap.largerConvertPolicy = largerConvertPolicy;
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
    const QString ds = snap.discordTargetSize.trimmed();
    general["discord_target_size"] = ds.isEmpty() ? QStringLiteral("10MB") : ds;
    general["auto_strip_metadata"] = snap.autoStripMetadata;
    general["larger_convert_policy"] = normalizeLargerConvertPolicy(snap.largerConvertPolicy);
    root["general"] = general;

    QJsonObject contextMenu;
    QJsonArray actions;
    QStringList seenActions;
    for (const QString &action : snap.enabledActions) {
        const QString migrated = migrateActionId(action);
        if (!migrated.isEmpty() && !seenActions.contains(migrated)) {
            seenActions.append(migrated);
            actions.append(migrated);
        }
    }
    contextMenu["enabled_actions"] = actions;
    contextMenu["dolphin_top_level"] = snap.dolphinTopLevel;
    contextMenu["dolphin_flat_menu"] = snap.dolphinFlatMenu;
    QJsonArray pinned;
    QStringList seenPinned;
    for (const QString &action : snap.pinnedActions) {
        const QString migrated = migrateActionId(action);
        if (!migrated.isEmpty() && !seenPinned.contains(migrated)) {
            seenPinned.append(migrated);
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
    if (m_loadState) {
        ++m_loadState->generation;
    }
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
    if (m_loadState) {
        ++m_loadState->generation;
    }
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
