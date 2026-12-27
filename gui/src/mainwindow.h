#pragma once

#include <QMainWindow>
#include <QTabWidget>
#include <QSlider>
#include <QCheckBox>
#include <QComboBox>
#include <QSpinBox>
#include <QLabel>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QLineEdit>
#include <QTableWidget>
#include <QHeaderView>
#include <QFileSystemWatcher>
#include "configmanager.h"

#include <QTimer>

class QFrame;

class MainWindow : public QMainWindow {
    Q_OBJECT

public:
    explicit MainWindow(QWidget *parent = nullptr);
    ~MainWindow() override = default;
    void captureScreenshots(const QString &outputDir);
    static bool showItemInFileManager(
        const QString &filePath,
        const QString &dbusService = QStringLiteral("org.freedesktop.FileManager1")
    );

private slots:
    void onActionCheckChanged();
    void onLanguageChanged(int index);
    void onHistorySelectionChanged();
    void saveSettings();
    void saveSettingsNow();

protected:
    void closeEvent(QCloseEvent *event) override;

private:
    void setupUi();
    QString currentLanguage() const;
    QWidget* createConvertTab();
    QWidget* createPhotosTab();
    QWidget* createVideosTab();
    QWidget* createMusicTab();
    QWidget* createDocumentsTab();
    QWidget* createHistoryTab();
    QWidget* createSettingsTab();
    QWidget* createAboutTab();

    void loadHistoryData();
    void clearHistoryData();
    void showHistoryError(int row);
    void updateProcessMonitor(bool force = false);
    void checkIntegrationStatusAsync();
    void updateIntegrationBanner();
    void setupConfigWatcher();
    void applyConfigToUi();
    void reloadConfigToUi();
    void flushSettingsSync();
    void saveSettingsNowWithCallback(std::function<void(bool)> onComplete);
    void runKonvertCommandAsync(QPushButton *btn, const QStringList &args, std::function<void(bool, const QString &)> onDone);

    QWidget* createCard(const QString &title, QWidget *contentWidget);
    QCheckBox* createActionCheckBox(const QString &id, const QString &label, const QString &tooltip, const QString &iconName, QWidget *parent);

    ConfigManager m_config;
    QList<QCheckBox*> m_actionCheckBoxes;

    // Photos
    QSlider *m_photoQualitySlider = nullptr;
    QLabel *m_photoQualityLabel = nullptr;
    QCheckBox *m_photoLosslessCheck = nullptr;

    // Videos
    QSlider *m_videoCrfSlider = nullptr;
    QLabel *m_videoCrfLabel = nullptr;
    QComboBox *m_videoPresetCombo = nullptr;
    QComboBox *m_videoHwaccelCombo = nullptr;
    QCheckBox *m_videoLosslessCheck = nullptr;
    QLabel *m_videoLosslessWarnLabel = nullptr;

    // Music
    QComboBox *m_audioBitrateCombo = nullptr;

    // Documents
    QSpinBox *m_pdfDpiSpin = nullptr;

    // History
    QTableWidget *m_historyTable = nullptr;
    QLabel *m_totalOperationsLabel = nullptr;
    QLabel *m_totalSavingsLabel = nullptr;
    QWidget *m_previewPanel = nullptr;
    QLabel *m_previewThumbLabel = nullptr;
    QLabel *m_previewTitleLabel = nullptr;
    QLabel *m_previewPathLabel = nullptr;
    QPushButton *m_previewOpenBtn = nullptr;
    QPushButton *m_previewDolphinBtn = nullptr;
    QString m_selectedOutputPath;

    // General & Settings
    QCheckBox *m_notifyCheck = nullptr;
    QComboBox *m_langCombo = nullptr;
    QComboBox *m_namingModeCombo = nullptr;
    QCheckBox *m_deleteOriginalCheck = nullptr;
    QCheckBox *m_skipSameExtCheck = nullptr;
    QCheckBox *m_skipIfLargerCheck = nullptr;
    QComboBox *m_dolphinTopLevelCombo = nullptr;
    QCheckBox *m_dolphinFlatMenuCheck = nullptr;
    QLineEdit *m_outputDirEdit = nullptr;
    QFrame *m_integrationBanner = nullptr;
    QLabel *m_integrationBannerLabel = nullptr;
    QPushButton *m_integrationInstallBtn = nullptr;
    QStringList m_missingManagers;
    bool m_integrationBannerDismissed = false;
    QLabel *m_processStatusLabel = nullptr;
    QPushButton *m_pauseResumeProcessBtn = nullptr;
    QPushButton *m_cancelProcessBtn = nullptr;
    bool m_activeProcessPaused = false;
    QPlainTextEdit *m_depsStatusEdit = nullptr;
    int m_settingsTabIndex = -1;
    qint64 m_lastMonitoredPid = -2;
    bool m_lastMonitoredPaused = false;
    QString m_lastMonitoredLang;
    quint64 m_previewRequestId = 0;
    QTimer *m_processMonitorTimer = nullptr;
    QTabWidget *m_rootTabWidget = nullptr;
    QTimer *m_saveTimer = nullptr;
    QTimer *m_reloadGuardTimer = nullptr;
    QTimer *m_configWatchDebounceTimer = nullptr;
    QFileSystemWatcher *m_configWatcher = nullptr;
    bool m_isSavingConfig = false;
    bool m_isClosing = false;
    quint64 m_saveGeneration = 0;
    quint64 m_reloadGeneration = 0;
    QString m_activeUiLanguage;
};
