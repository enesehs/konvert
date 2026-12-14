#include "mainwindow.h"
#include "translator.h"
#include <QApplication>
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QGridLayout>
#include <QGroupBox>
#include <QLabel>
#include <QPushButton>
#include <QIcon>
#include <QFrame>
#include <QScrollArea>
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include <QStandardPaths>
#include <QDir>
#include <QPixmap>
#include <QTextBrowser>
#include <QFontDatabase>
#include <QDesktopServices>
#include <QUrl>
#include <QProcess>
#include <QFileIconProvider>
#include <QFileInfo>
#include <QSysInfo>
#include <QFile>
#include <QMessageBox>
#include <QCloseEvent>
#include <QImageReader>
#include <QFileDialog>
#include <QShortcut>
#include <QPointer>
#include <QSharedPointer>
#include <QSignalBlocker>
#include <QThreadPool>
#include <QMetaObject>
#include <cmath>

#ifndef KONVERT_APP_VERSION
#define KONVERT_APP_VERSION "v0.6.1"
#endif

#include "mainwindow_helpers.h"

MainWindow::MainWindow(QWidget *parent)
    : QMainWindow(parent)
{
    setupUi();

    // Slider her tik'te config yazıp menü senkronu başlatmasın: 400 ms debounce.
    m_saveTimer = new QTimer(this);
    m_saveTimer->setSingleShot(true);
    m_saveTimer->setInterval(400);
    connect(m_saveTimer, &QTimer::timeout, this, &MainWindow::saveSettingsNow);

    m_reloadGuardTimer = new QTimer(this);
    m_reloadGuardTimer->setSingleShot(true);
    m_reloadGuardTimer->setInterval(300);
    connect(m_reloadGuardTimer, &QTimer::timeout, this, [this]() {
        m_isSavingConfig = false;
    });

    m_processMonitorTimer = new QTimer(this);
    m_processMonitorTimer->setInterval(2000);
    connect(m_processMonitorTimer, &QTimer::timeout, this, [this]() {
        updateProcessMonitor(false);
    });
    m_processMonitorTimer->start();

    setupConfigWatcher();
    QTimer::singleShot(150, this, &MainWindow::checkIntegrationStatusAsync);

    // Shortcuts & Accessibility (P3-14)
    auto *f1Shortcut = new QShortcut(QKeySequence::HelpContents, this);
    connect(f1Shortcut, &QShortcut::activated, this, [this]() {
        if (m_rootTabWidget) m_rootTabWidget->setCurrentIndex(3);
    });

    auto *quitShortcut = new QShortcut(QKeySequence::Quit, this);
    connect(quitShortcut, &QShortcut::activated, this, &QWidget::close);

    auto *closeShortcut = new QShortcut(QKeySequence::Close, this);
    connect(closeShortcut, &QShortcut::activated, this, &QWidget::close);

    auto *refreshShortcut = new QShortcut(QKeySequence::Refresh, this);
    connect(refreshShortcut, &QShortcut::activated, this, [this]() {
        loadHistoryData();
        updateProcessMonitor(true);
    });

    setWindowTitle("Konvert");
    setWindowIcon(QIcon(":/logo.svg"));
    resize(700, 740);
}

QString MainWindow::currentLanguage() const {
    return AppTranslator::getActiveLanguage(m_config.language);
}

QWidget* MainWindow::createCard(const QString &title, QWidget *contentWidget) {
    auto *frame = new QFrame(this);
    frame->setObjectName("konvertCard");
    frame->setFrameShape(QFrame::NoFrame);
    frame->setStyleSheet(
        "QFrame#konvertCard { "
        "  border: none; "
        "  border-radius: 8px; "
        "  background-color: palette(alternate-base); "
        "  margin-top: 2px; "
        "  margin-bottom: 6px; "
        "}"
    );

    auto *layout = new QVBoxLayout(frame);
    layout->setContentsMargins(16, 14, 16, 14);
    layout->setSpacing(8);

    if (!title.isEmpty()) {
        auto *lblTitle = new QLabel(QString("<b>%1</b>").arg(title.toHtmlEscaped()), frame);
        lblTitle->setStyleSheet("font-size: 1.02em; border: none; background: transparent; margin-bottom: 2px;");
        layout->addWidget(lblTitle);
    }

    layout->addWidget(contentWidget);

    return frame;
}

QCheckBox* MainWindow::createActionCheckBox(
    const QString &id,
    const QString &label,
    const QString &tooltip,
    const QString &iconName,
    QWidget *parent
) {
    auto *cb = new QCheckBox(label, parent);
    if (!iconName.isEmpty()) {
        QIcon ic = QIcon::fromTheme(iconName);
        if (ic.isNull()) {
            QString fallback = iconName;
            fallback.remove("-symbolic");
            if (fallback.startsWith("konvert-")) {
                if (fallback == "konvert-image") fallback = "image-x-generic";
                else if (fallback == "konvert-video") fallback = "video-x-generic";
                else if (fallback == "konvert-audio") fallback = "audio-x-generic";
                else if (fallback == "konvert-document") fallback = "x-office-document";
                else if (fallback == "konvert-compress") fallback = "transform-scale";
                else if (fallback == "konvert-shield") fallback = "security-high";
                else if (fallback == "konvert-monitor") fallback = "video-display";
                else if (fallback == "konvert-globe") fallback = "network-workgroup";
                else if (fallback == "konvert-mail") fallback = "mail-attachment";
                else if (fallback == "konvert-folder") fallback = "folder-pictures";
                else if (fallback == "konvert-layers") fallback = "x-office-document";
                else if (fallback == "konvert-scaling") fallback = "transform-scale";
            }
            ic = QIcon::fromTheme(fallback);
        }
        cb->setIcon(ic);
    }
    if (!tooltip.isEmpty()) {
        cb->setToolTip(tooltip);
    }
    cb->setProperty("actionId", id);
    cb->setChecked(m_config.enabledActions.contains(id));
    cb->setStyleSheet("QCheckBox { font-size: 1.0em; padding: 4px 0; }");

    connect(cb, &QCheckBox::toggled, this, &MainWindow::onActionCheckChanged);
    m_actionCheckBoxes.append(cb);
    return cb;
}

void MainWindow::setupUi() {
    m_actionCheckBoxes.clear();
    m_videoLosslessWarnLabel = nullptr;
    m_depsStatusEdit = nullptr;
    m_integrationBanner = nullptr;
    m_integrationBannerLabel = nullptr;
    m_integrationInstallBtn = nullptr;
    m_skipIfLargerCheck = nullptr;
    m_dolphinTopLevelCombo = nullptr;
    m_dolphinFlatMenuCheck = nullptr;
    m_lastMonitoredPid = -2;
    if (auto *oldCentral = takeCentralWidget()) {
        oldCentral->hide();
        oldCentral->deleteLater();
    }

    auto *central = new QWidget(this);
    auto *mainLayout = new QVBoxLayout(central);
    mainLayout->setContentsMargins(12, 12, 12, 12);

    const QString lang = currentLanguage();
    m_activeUiLanguage = lang;

    m_integrationBanner = new QFrame(central);
    m_integrationBanner->setObjectName("integrationBanner");
    m_integrationBanner->setFrameShape(QFrame::StyledPanel);
    m_integrationBanner->setStyleSheet(
        "QFrame#integrationBanner { "
        "  background-color: rgba(245, 158, 11, 0.14); "
        "  border: 1px solid rgba(217, 119, 6, 0.55); "
        "  border-radius: 6px; "
        "}"
    );
    auto *bannerLayout = new QHBoxLayout(m_integrationBanner);
    bannerLayout->setContentsMargins(12, 8, 12, 8);
    bannerLayout->setSpacing(10);

    auto *bannerIcon = new QLabel(m_integrationBanner);
    const QIcon warnIc = QIcon::fromTheme("dialog-warning-symbolic", QIcon::fromTheme("dialog-information-symbolic"));
    bannerIcon->setPixmap(warnIc.pixmap(20, 20));
    bannerIcon->setStyleSheet("border: none; background: transparent;");
    bannerLayout->addWidget(bannerIcon);

    m_integrationBannerLabel = new QLabel(m_integrationBanner);
    m_integrationBannerLabel->setWordWrap(true);
    m_integrationBannerLabel->setStyleSheet("border: none; background: transparent;");
    bannerLayout->addWidget(m_integrationBannerLabel, 1);

    m_integrationInstallBtn = new QPushButton(
        QIcon::fromTheme("system-software-install-symbolic"),
        trKey("btn_install_integration", lang),
        m_integrationBanner
    );
    connect(m_integrationInstallBtn, &QPushButton::clicked, this, [this]() {
        const QString activeLang = currentLanguage();
        runKonvertCommandAsync(m_integrationInstallBtn, {QStringLiteral("--install-all")}, [this, activeLang](bool ok, const QString &out) {
            if (ok) {
                m_missingManagers.clear();
                updateIntegrationBanner();
                const QString msg = out.isEmpty() ? trKey("msg_install_ok", activeLang) : out;
                QMessageBox::information(this, trKey("btn_install_integration", activeLang), msg);
            } else {
                const QString msg = out.isEmpty() ? trKey("msg_install_fail", activeLang) : out;
                QMessageBox::warning(this, trKey("btn_install_integration", activeLang), msg);
            }
        });
    });
    bannerLayout->addWidget(m_integrationInstallBtn);

    auto *dismissBtn = new QPushButton(QStringLiteral("×"), m_integrationBanner);
    dismissBtn->setFlat(true);
    dismissBtn->setFixedSize(26, 26);
    dismissBtn->setToolTip(trKey("btn_dismiss", lang));
    dismissBtn->setAccessibleName(trKey("btn_dismiss", lang));
    connect(dismissBtn, &QPushButton::clicked, this, [this]() {
        m_integrationBannerDismissed = true;
        if (m_integrationBanner) {
            m_integrationBanner->setVisible(false);
        }
    });
    bannerLayout->addWidget(dismissBtn);

    m_integrationBanner->setVisible(false);
    mainLayout->addWidget(m_integrationBanner);
    updateIntegrationBanner();

    m_rootTabWidget = new QTabWidget(this);
    m_rootTabWidget->setDocumentMode(true);
    m_rootTabWidget->setStyleSheet("QTabWidget::pane { border: none; }");

    m_rootTabWidget->addTab(createConvertTab(), QIcon::fromTheme("document-edit-symbolic"), trKey("tab_convert", lang));
    const int historyTabIndex = m_rootTabWidget->addTab(createHistoryTab(), QIcon::fromTheme("view-history-symbolic"), trKey("tab_history", lang));
    m_settingsTabIndex = m_rootTabWidget->addTab(createSettingsTab(), QIcon::fromTheme("configure-symbolic", QIcon::fromTheme("preferences-system-symbolic")), trKey("tab_settings", lang));
    m_rootTabWidget->addTab(createAboutTab(), QIcon::fromTheme("help-about-symbolic"), trKey("tab_about", lang));

    // CLI'den yapılan dönüşümler sekme açılınca tembel olarak yüklensin.
    connect(m_rootTabWidget, &QTabWidget::currentChanged, this, [this, historyTabIndex](int index) {
        if (index == historyTabIndex) {
            loadHistoryData();
        } else if (index == m_settingsTabIndex) {
            updateProcessMonitor(true);
        }
    });

    mainLayout->addWidget(m_rootTabWidget);
    setCentralWidget(central);
}

void MainWindow::onActionCheckChanged() {
    QStringList enabled;
    for (auto *cb : m_actionCheckBoxes) {
        if (cb->isChecked()) {
            enabled.append(cb->property("actionId").toString());
        }
    }
    m_config.enabledActions = enabled;
    saveSettings();
}

void MainWindow::captureScreenshots(const QString &outputDir) {
    QDir().mkpath(outputDir);
    resize(740, 780);
    show();
    QApplication::processEvents();

    if (m_rootTabWidget) {
        m_rootTabWidget->setCurrentIndex(0);
        QApplication::processEvents();
        grab().save(QDir(outputDir).filePath("screenshot_convert.png"));

        m_rootTabWidget->setCurrentIndex(1);
        if (m_historyTable && m_historyTable->rowCount() > 0) {
            m_historyTable->selectRow(0);
        }
        QApplication::processEvents();
        grab().save(QDir(outputDir).filePath("screenshot_history.png"));

        m_rootTabWidget->setCurrentIndex(2);
        QApplication::processEvents();
        grab().save(QDir(outputDir).filePath("screenshot_settings.png"));

        m_rootTabWidget->setCurrentIndex(3);
        QApplication::processEvents();
        grab().save(QDir(outputDir).filePath("screenshot_about.png"));
    }
}

void MainWindow::onLanguageChanged(int index) {
    if (!m_langCombo) return;
    QString langCode = m_langCombo->itemData(index).toString();
    if (m_config.language != langCode) {
        const int prevTab = m_rootTabWidget ? m_rootTabWidget->currentIndex() : 0;
        m_config.language = langCode;
        saveSettings();
        QTimer::singleShot(0, this, [this, prevTab]() {
            setupUi();
            if (m_rootTabWidget && prevTab >= 0 && prevTab < m_rootTabWidget->count()) {
                m_rootTabWidget->setCurrentIndex(prevTab);
            }
        });
    }
}

void MainWindow::saveSettings() {
    if (m_saveTimer) {
        m_saveTimer->start();
    } else {
        saveSettingsNow();
    }
}

void MainWindow::runKonvertCommandAsync(
    QPushButton *btn,
    const QStringList &args,
    std::function<void(bool, const QString &)> onDone
) {
    QPointer<QPushButton> btnPtr(btn);
    if (btnPtr) {
        btnPtr->setEnabled(false);
    }

    auto *proc = new QProcess(this);
    auto *timeoutTimer = new QTimer(proc);
    timeoutTimer->setSingleShot(true);
    auto completed = QSharedPointer<bool>::create(false);

    connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
        this, [this, proc, timeoutTimer, btnPtr, completed, cb = onDone](int exitCode, QProcess::ExitStatus exitStatus) {
            if (*completed) return;
            *completed = true;
            timeoutTimer->stop();
            if (btnPtr) {
                btnPtr->setEnabled(true);
            }
            QString out = QString::fromUtf8(proc->readAllStandardOutput()).trimmed();
            const QString err = QString::fromUtf8(proc->readAllStandardError()).trimmed();
            if (out.isEmpty()) {
                out = err;
            } else if (!err.isEmpty() && (exitStatus != QProcess::NormalExit || exitCode != 0)) {
                out += "\n" + err;
            }
            const bool ok = (exitStatus == QProcess::NormalExit && exitCode == 0);
            proc->deleteLater();
            if (cb) cb(ok, out);
        });

    connect(proc, &QProcess::errorOccurred,
        this, [this, proc, timeoutTimer, btnPtr, completed, cb = onDone](QProcess::ProcessError) {
            if (*completed) return;
            *completed = true;
            timeoutTimer->stop();
            if (btnPtr) {
                btnPtr->setEnabled(true);
            }
            const QString errMsg = proc->errorString();
            proc->deleteLater();
            if (cb) cb(false, errMsg);
        });

    connect(timeoutTimer, &QTimer::timeout,
        this, [this, proc, btnPtr, completed, cb = onDone]() {
            if (*completed) return;
            *completed = true;
            if (btnPtr) {
                btnPtr->setEnabled(true);
            }
            if (proc->state() != QProcess::NotRunning) {
                connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
                        proc, &QObject::deleteLater);
                proc->kill();
            } else {
                proc->deleteLater();
            }
            if (cb) cb(false, QStringLiteral("Process timed out"));
        });

    timeoutTimer->start(15000);
    proc->start(ConfigManager::findKonvertBinary(), args);
}

void MainWindow::saveSettingsNow() {
    saveSettingsNowWithCallback(nullptr);
}

void MainWindow::saveSettingsNowWithCallback(std::function<void(bool)> onComplete) {
    if (m_saveTimer && m_saveTimer->isActive()) {
        m_saveTimer->stop();
    }
    m_isSavingConfig = true;
    if (m_reloadGuardTimer) {
        m_reloadGuardTimer->stop();
    }
    const quint64 gen = ++m_saveGeneration;
    m_config.saveAsync(this, [this, gen, cb = std::move(onComplete)](bool ok) {
        if (!ok && !m_isClosing) {
            const QString lang = currentLanguage();
            QMessageBox::warning(
                this,
                trKey("msg_save_err_title", lang),
                trKey("msg_save_err_body", lang));
        }
        const QString configPath = ConfigManager::getConfigPath();
        if (m_configWatcher && QFile::exists(configPath) && !m_configWatcher->files().contains(configPath)) {
            m_configWatcher->addPath(configPath);
        }
        if (gen == m_saveGeneration && !m_config.isSaveInFlight()) {
            if (m_reloadGuardTimer) {
                m_reloadGuardTimer->start();
            } else {
                m_isSavingConfig = false;
            }
        }
        if (cb) {
            cb(ok);
        }
    });
}

void MainWindow::flushSettingsSync() {
    m_isSavingConfig = true;
    if (m_reloadGuardTimer) {
        m_reloadGuardTimer->stop();
    }
    m_config.save();
    m_isSavingConfig = false;
}

void MainWindow::setupConfigWatcher() {
    const QString configPath = ConfigManager::getConfigPath();
    const QString configDir = QFileInfo(configPath).absolutePath();
    QDir().mkpath(configDir);

    if (!m_configWatchDebounceTimer) {
        m_configWatchDebounceTimer = new QTimer(this);
        m_configWatchDebounceTimer->setSingleShot(true);
        m_configWatchDebounceTimer->setInterval(250);
        connect(m_configWatchDebounceTimer, &QTimer::timeout, this, &MainWindow::reloadConfigToUi);
    }

    if (!m_configWatcher) {
        m_configWatcher = new QFileSystemWatcher(this);
    }
    if (!m_configWatcher->directories().contains(configDir)) {
        m_configWatcher->addPath(configDir);
    }
    if (QFile::exists(configPath) && !m_configWatcher->files().contains(configPath)) {
        m_configWatcher->addPath(configPath);
    }

    auto handleFsEvent = [this, configPath]() {
        if (m_configWatcher && QFile::exists(configPath) && !m_configWatcher->files().contains(configPath)) {
            m_configWatcher->addPath(configPath);
        }
        if (m_isSavingConfig || (m_saveTimer && m_saveTimer->isActive()) || m_config.isSaveInFlight()) {
            return;
        }
        if (m_configWatchDebounceTimer) {
            m_configWatchDebounceTimer->start();
        }
    };

    connect(m_configWatcher, &QFileSystemWatcher::fileChanged, this, [handleFsEvent](const QString &) {
        handleFsEvent();
    });
    connect(m_configWatcher, &QFileSystemWatcher::directoryChanged, this, [handleFsEvent](const QString &) {
        handleFsEvent();
    });
}

void MainWindow::reloadConfigToUi() {
    if (m_isClosing || m_isSavingConfig || (m_saveTimer && m_saveTimer->isActive()) || m_config.isSaveInFlight()) {
        return;
    }
    const quint64 reloadGen = ++m_reloadGeneration;
    const quint64 saveGen = m_saveGeneration;
    m_config.loadAsync(this, [this, reloadGen, saveGen](bool /*ok*/) {
        if (m_isClosing
            || reloadGen != m_reloadGeneration
            || saveGen != m_saveGeneration
            || m_isSavingConfig
            || (m_saveTimer && m_saveTimer->isActive())
            || m_config.isSaveInFlight()) {
            return;
        }
        if (currentLanguage() != m_activeUiLanguage) {
            const int prevTab = m_rootTabWidget ? m_rootTabWidget->currentIndex() : 0;
            setupUi();
            if (m_rootTabWidget && prevTab >= 0 && prevTab < m_rootTabWidget->count()) {
                m_rootTabWidget->setCurrentIndex(prevTab);
            }
        } else {
            applyConfigToUi();
        }
    });
}

void MainWindow::applyConfigToUi() {

    if (m_photoQualitySlider) {
        const QSignalBlocker blocker(m_photoQualitySlider);
        m_photoQualitySlider->setValue(m_config.imageQuality);
        m_photoQualitySlider->setEnabled(!m_config.imageLossless);
    }
    if (m_photoQualityLabel) {
        m_photoQualityLabel->setText(QString("%1%").arg(m_config.imageQuality));
    }
    if (m_photoLosslessCheck) {
        const QSignalBlocker blocker(m_photoLosslessCheck);
        m_photoLosslessCheck->setChecked(m_config.imageLossless);
    }

    if (m_videoCrfSlider) {
        const QSignalBlocker blocker(m_videoCrfSlider);
        m_videoCrfSlider->setValue(m_config.videoCrf);
        m_videoCrfSlider->setEnabled(!m_config.videoLossless);
    }
    if (m_videoCrfLabel) {
        m_videoCrfLabel->setText(QString::number(m_config.videoCrf));
    }
    if (m_videoPresetCombo) {
        const QSignalBlocker blocker(m_videoPresetCombo);
        const QString preset = m_config.videoPreset.trimmed().toLower();
        int idx = m_videoPresetCombo->findText(preset);
        if (idx < 0 && !preset.isEmpty()) {
            m_videoPresetCombo->addItem(preset);
            idx = m_videoPresetCombo->findText(preset);
        }
        if (idx >= 0) m_videoPresetCombo->setCurrentIndex(idx);
    }
    if (m_videoLosslessCheck) {
        const QSignalBlocker blocker(m_videoLosslessCheck);
        m_videoLosslessCheck->setChecked(m_config.videoLossless);
    }
    if (m_videoLosslessWarnLabel) {
        m_videoLosslessWarnLabel->setVisible(m_config.videoLossless);
    }
    if (m_videoHwaccelCombo) {
        const QSignalBlocker blocker(m_videoHwaccelCombo);
        const QString hwaccel = m_config.videoHwaccel.trimmed().toLower();
        int idx = m_videoHwaccelCombo->findData(hwaccel);
        if (idx < 0 && !hwaccel.isEmpty()) {
            m_videoHwaccelCombo->addItem(hwaccel, hwaccel);
            idx = m_videoHwaccelCombo->findData(hwaccel);
        }
        if (idx >= 0) m_videoHwaccelCombo->setCurrentIndex(idx);
    }

    if (m_audioBitrateCombo) {
        const QSignalBlocker blocker(m_audioBitrateCombo);
        const QString bitrate = m_config.audioBitrate.trimmed().toLower();
        int idx = m_audioBitrateCombo->findText(bitrate);
        if (idx >= 0) {
            m_audioBitrateCombo->setCurrentIndex(idx);
        } else if (!bitrate.isEmpty()) {
            m_audioBitrateCombo->setEditText(bitrate);
        }
    }
    if (m_pdfDpiSpin) {
        const QSignalBlocker blocker(m_pdfDpiSpin);
        m_pdfDpiSpin->setValue(m_config.pdfDpi);
    }
    if (m_notifyCheck) {
        const QSignalBlocker blocker(m_notifyCheck);
        m_notifyCheck->setChecked(m_config.notificationEnabled);
    }
    if (m_outputDirEdit) {
        const QSignalBlocker blocker(m_outputDirEdit);
        m_outputDirEdit->setText(m_config.outputDirectory);
    }
    if (m_namingModeCombo) {
        const QSignalBlocker blocker(m_namingModeCombo);
        int idx = m_namingModeCombo->findData(m_config.namingMode);
        m_namingModeCombo->setCurrentIndex(idx >= 0 ? idx : 0);
    }
    if (m_deleteOriginalCheck) {
        const QSignalBlocker blocker(m_deleteOriginalCheck);
        m_deleteOriginalCheck->setChecked(m_config.deleteOriginal);
    }
    if (m_skipSameExtCheck) {
        const QSignalBlocker blocker(m_skipSameExtCheck);
        m_skipSameExtCheck->setChecked(m_config.skipSameExt);
    }
    if (m_skipIfLargerCheck) {
        const QSignalBlocker blocker(m_skipIfLargerCheck);
        m_skipIfLargerCheck->setChecked(m_config.skipIfLarger);
    }
    if (m_dolphinTopLevelCombo) {
        const QSignalBlocker blocker(m_dolphinTopLevelCombo);
        const int idx = m_dolphinTopLevelCombo->findData(m_config.dolphinTopLevel);
        if (idx >= 0) m_dolphinTopLevelCombo->setCurrentIndex(idx);
    }
    if (m_dolphinFlatMenuCheck) {
        const QSignalBlocker blocker(m_dolphinFlatMenuCheck);
        m_dolphinFlatMenuCheck->setChecked(m_config.dolphinFlatMenu);
    }
    if (m_langCombo) {
        const QSignalBlocker blocker(m_langCombo);
        selectComboLanguage(m_langCombo, m_config.language);
    }

    for (auto *cb : m_actionCheckBoxes) {
        if (cb) {
            const QSignalBlocker blocker(cb);
            QString id = cb->property("actionId").toString();
            cb->setChecked(m_config.enabledActions.contains(id));
        }
    }
}

void MainWindow::checkIntegrationStatusAsync() {
    auto *proc = new QProcess(this);
    connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
        this, [this, proc](int exitCode, QProcess::ExitStatus exitStatus) {
            const QByteArray raw = proc->readAllStandardOutput();
            proc->deleteLater();
            if (exitStatus != QProcess::NormalExit || exitCode != 0) {
                return;
            }
            const QJsonDocument doc = QJsonDocument::fromJson(raw);
            if (!doc.isObject()) {
                return;
            }
            const QJsonObject root = doc.object();
            if (!root.value("any_missing").toBool(false)) {
                m_missingManagers.clear();
                updateIntegrationBanner();
                return;
            }
            QStringList missing;
            const QJsonArray managers = root.value("managers").toArray();
            for (const QJsonValue &val : managers) {
                const QJsonObject mgr = val.toObject();
                if (mgr.value("detected").toBool(false) && !mgr.value("installed").toBool(false)) {
                    const QString name = mgr.value("name").toString().trimmed();
                    if (!name.isEmpty()) {
                        missing.append(name);
                    }
                }
            }
            m_missingManagers = missing;
            updateIntegrationBanner();
        });
    connect(proc, &QProcess::errorOccurred, this, [proc](QProcess::ProcessError) {
        proc->deleteLater();
    });
    proc->start(ConfigManager::findKonvertBinary(), {QStringLiteral("--integration-status-json")});
}

void MainWindow::updateIntegrationBanner() {
    if (!m_integrationBanner || !m_integrationBannerLabel) return;
    if (m_integrationBannerDismissed || m_missingManagers.isEmpty()) {
        m_integrationBanner->setVisible(false);
        return;
    }
    const QString lang = currentLanguage();
    m_integrationBannerLabel->setText(
        trKey("banner_missing_integration", lang).arg(m_missingManagers.join(QStringLiteral(", ")))
    );
    m_integrationBanner->setVisible(true);
}

void MainWindow::closeEvent(QCloseEvent *event) {
    m_isClosing = true;
    if (m_saveTimer && m_saveTimer->isActive()) {
        m_saveTimer->stop();
        if (m_config.isSaveInFlight()) {
            saveSettingsNow();
        } else {
            flushSettingsSync();
        }
    }
    if (m_config.isSaveInFlight()) {
        m_config.flushAsyncSaves(5000);
    }
    QMainWindow::closeEvent(event);
}
