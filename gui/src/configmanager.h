#pragma once

#include <QByteArray>
#include <QSharedPointer>
#include <QString>
#include <QStringList>
#include <functional>

class QObject;

class ConfigManager {
public:
    ConfigManager();
    ~ConfigManager();
    ConfigManager(const ConfigManager &) = delete;
    ConfigManager &operator=(const ConfigManager &) = delete;

    void resetDefaults();
    bool load();
    bool save();
    void saveAsync(QObject *context, std::function<void(bool)> callback);
    bool flushAsyncSaves(int timeoutMs = 5000);
    bool isSaveInFlight() const;
    void syncContextMenu();

    // General
    bool notificationEnabled = true;
    QString outputDirectory; // empty = input file directory
    QString language = "auto";
    QString namingMode = "replace"; // "replace" or "append"
    bool deleteOriginal = false;
    bool skipSameExt = false;
    bool skipIfLarger = true;

    // Context Menu Actions
    QStringList enabledActions;
    bool dolphinTopLevel = true;
    bool dolphinFlatMenu = false;
    QStringList pinnedActions;

    // Image
    int imageQuality = 85;
    bool imageLossless = false;

    // Video
    int videoCrf = 23;
    QString videoPreset = "medium";
    bool videoLossless = false;
    QString videoHwaccel = "auto";

    // Audio
    QString audioBitrate = "192k";

    // Document
    int pdfDpi = 300;

    static QString getConfigPath();
    static QString findKonvertBinary();

private:
    struct ConfigSnapshot;
    struct AsyncSaveState;

    ConfigSnapshot captureSnapshot() const;
    static QByteArray buildConfigJsonFromSnapshot(const ConfigSnapshot &snap);
    static bool saveFallbackFromSnapshot(const ConfigSnapshot &snap);
    static void startAsyncProcess(const QSharedPointer<AsyncSaveState> &state);

    QByteArray buildConfigJson() const;
    bool applyFromJsonBytes(const QByteArray &jsonBytes);
    bool saveFallback();

    QSharedPointer<AsyncSaveState> m_asyncState;
};
