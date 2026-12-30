#include "configmanager_snapshot.h"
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


using konvert::config_detail::migrateActionId;
using konvert::config_detail::normalizeLargerConvertPolicy;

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

