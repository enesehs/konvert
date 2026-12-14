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
#include <QDialog>
#include <QDialogButtonBox>
#include <cmath>
#include <limits>

#ifndef KONVERT_APP_VERSION
#define KONVERT_APP_VERSION "v0.6.0"
#endif

#include "mainwindow_helpers.h"

static QString getCacheBaseDir() {
    return QDir(QStandardPaths::writableLocation(QStandardPaths::GenericCacheLocation)).filePath("konvert");
}

static bool pidIsActiveKonvert(qint64 pid) {
    if (pid <= 0) return false;
    QFile commFile(QString("/proc/%1/comm").arg(pid));
    if (commFile.open(QIODevice::ReadOnly | QIODevice::Text)) {
        QString comm = QTextStream(&commFile).readLine().trimmed();
        if (comm == "konvert") {
            return true;
        }
    }
    QFileInfo exeInfo(QString("/proc/%1/exe").arg(pid));
    if (exeInfo.exists()) {
        QString target = exeInfo.symLinkTarget();
        return QFileInfo(target).fileName() == "konvert";
    }
    return false;
}

static qint64 parsePidFile(const QString &pidPath) {
    QFile file(pidPath);
    if (!file.exists() || !file.open(QIODevice::ReadOnly | QIODevice::Text)) {
        return 0;
    }
    bool ok = false;
    qint64 pid = QTextStream(&file).readLine().trimmed().toLongLong(&ok);
    return (ok && pidIsActiveKonvert(pid)) ? pid : 0;
}

static qint64 getActiveKonvertPid() {
    const QString base = getCacheBaseDir();
    QDir pidsDir(QDir(base).filePath("pids"));
    if (pidsDir.exists()) {
        const QStringList entries = pidsDir.entryList({"*.pid"}, QDir::Files);
        for (const QString &name : entries) {
            qint64 pid = parsePidFile(pidsDir.filePath(name));
            if (pid > 0) return pid;
        }
    }
    return parsePidFile(QDir(base).filePath("running.pid"));
}

static bool isPidPaused(qint64 pid) {
    if (pid <= 0) return false;
    const QString base = getCacheBaseDir();
    return QFileInfo::exists(QDir(QDir(base).filePath("pids")).filePath(QString("%1.paused").arg(pid)));
}

static bool isValidDiscordTargetSize(const QString &raw) {
    const QString s = raw.trimmed().toLower();
    if (s.isEmpty()) {
        return false;
    }
    struct UnitSuffix {
        const char *suffix;
        double multiplier;
    };
    static constexpr UnitSuffix suffixes[] = {
        {"gib", 1024.0 * 1024.0 * 1024.0},
        {"gb",  1024.0 * 1024.0 * 1024.0},
        {"g",   1024.0 * 1024.0 * 1024.0},
        {"mib", 1024.0 * 1024.0},
        {"mb",  1024.0 * 1024.0},
        {"m",   1024.0 * 1024.0},
        {"kib", 1024.0},
        {"kb",  1024.0},
        {"k",   1024.0},
        {"b",   1.0},
    };
    QString numPart = s;
    double multiplier = 1024.0 * 1024.0;
    for (const auto &u : suffixes) {
        const QLatin1String suf(u.suffix);
        if (s.endsWith(suf)) {
            numPart = s.left(s.size() - suf.size());
            multiplier = u.multiplier;
            break;
        }
    }
    bool ok = false;
    const double value = numPart.trimmed().toDouble(&ok);
    if (!ok || !std::isfinite(value) || value <= 0.0) {
        return false;
    }
    const double bytes = std::round(value * multiplier);
    return bytes >= 1.0 && bytes <= static_cast<double>(std::numeric_limits<quint64>::max());
}

void MainWindow::updateProcessMonitor(bool force) {
    if (!m_processStatusLabel || !m_cancelProcessBtn) return;
    if (!force && (!isVisible() || (m_rootTabWidget && m_rootTabWidget->currentIndex() != m_settingsTabIndex))) {
        return;
    }

    const QString lang = currentLanguage();
    qint64 pid = getActiveKonvertPid();
    const bool paused = pid > 0 && isPidPaused(pid);

    if (!force && pid == m_lastMonitoredPid && paused == m_lastMonitoredPaused && lang == m_lastMonitoredLang) {
        return;
    }
    m_lastMonitoredPid = pid;
    m_lastMonitoredPaused = paused;
    m_lastMonitoredLang = lang;

    if (pid > 0) {
        m_activeProcessPaused = paused;
        if (paused) {
            m_processStatusLabel->setText(
                QString("<span style='color: #f39c12; font-weight: bold;'>||</span> %1")
                    .arg(trKey("lbl_process_paused", lang).arg(pid))
            );
            if (m_pauseResumeProcessBtn) {
                m_pauseResumeProcessBtn->setIcon(QIcon::fromTheme("media-playback-start-symbolic"));
                m_pauseResumeProcessBtn->setText(trKey("btn_resume_process", lang));
                m_pauseResumeProcessBtn->setEnabled(true);
            }
        } else {
            m_processStatusLabel->setText(
                QString("<span style='color: #27ae60; font-weight: bold;'>●</span> %1")
                    .arg(trKey("lbl_process_running", lang).arg(pid))
            );
            if (m_pauseResumeProcessBtn) {
                m_pauseResumeProcessBtn->setIcon(QIcon::fromTheme("media-playback-pause-symbolic"));
                m_pauseResumeProcessBtn->setText(trKey("btn_pause_process", lang));
                m_pauseResumeProcessBtn->setEnabled(true);
            }
        }
        m_cancelProcessBtn->setEnabled(true);
    } else {
        m_activeProcessPaused = false;
        m_processStatusLabel->setText(
            QString("<span style='color: #7f8c8d;'>○</span> %1")
                .arg(trKey("lbl_process_idle", lang))
        );
        if (m_pauseResumeProcessBtn) {
            m_pauseResumeProcessBtn->setIcon(QIcon::fromTheme("media-playback-pause-symbolic"));
            m_pauseResumeProcessBtn->setText(trKey("btn_pause_process", lang));
            m_pauseResumeProcessBtn->setEnabled(false);
        }
        m_cancelProcessBtn->setEnabled(false);
    }
}

QWidget* MainWindow::createSettingsTab() {
    const QString lang = currentLanguage();
    auto *scroll = new QScrollArea(this);
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);

    auto *container = new QWidget();
    auto *layout = new QVBoxLayout(container);
    layout->setContentsMargins(12, 12, 12, 12);
    layout->setSpacing(12);

    // --- Card 1: General Preferences ---
    auto *genWidget = new QWidget(container);
    auto *genLayout = new QVBoxLayout(genWidget);
    genLayout->setContentsMargins(4, 4, 4, 4);
    genLayout->setSpacing(12);

    // Language row
    auto *langRow = new QHBoxLayout();
    auto *lblLang = new QLabel(QString("<b>%1</b>").arg(trKey("lbl_language", lang)), genWidget);
    langRow->addWidget(lblLang);

    m_langCombo = new QComboBox(genWidget);
    lblLang->setBuddy(m_langCombo);
    m_langCombo->addItem(trKey("lang_auto", lang), "auto");
    m_langCombo->addItem("Türkçe", "tr");
    m_langCombo->addItem("English", "en");
    m_langCombo->addItem("Deutsch", "de");
    m_langCombo->addItem("Français", "fr");
    m_langCombo->addItem("Español", "es");
    m_langCombo->addItem("Italiano (CLI only)", "it");
    m_langCombo->addItem("Русский", "ru");
    m_langCombo->addItem("中文 (CLI only)", "zh");
    m_langCombo->addItem("日本語 (CLI only)", "ja");

    selectComboLanguage(m_langCombo, m_config.language);
    connect(m_langCombo, QOverload<int>::of(&QComboBox::currentIndexChanged), this, &MainWindow::onLanguageChanged);

    langRow->addWidget(m_langCombo);
    langRow->addStretch();
    genLayout->addLayout(langRow);

    // Notification checkbox
    m_notifyCheck = new QCheckBox(trKey("lbl_notifications", lang), genWidget);
    m_notifyCheck->setToolTip(trKey("tip_notifications", lang));
    m_notifyCheck->setChecked(m_config.notificationEnabled);
    connect(m_notifyCheck, &QCheckBox::toggled, this, [this](bool checked) {
        m_config.notificationEnabled = checked;
        saveSettings();
    });
    genLayout->addWidget(m_notifyCheck);

    // Output Directory selector (P3-10)
    auto *outDirLabel = new QLabel(QString("<b>%1</b>").arg(trKey("lbl_output_dir", lang)), genWidget);
    genLayout->addWidget(outDirLabel);

    auto *outDirRow = new QHBoxLayout();
    m_outputDirEdit = new QLineEdit(genWidget);
    outDirLabel->setBuddy(m_outputDirEdit);
    m_outputDirEdit->setReadOnly(true);
    m_outputDirEdit->setPlaceholderText(trKey("lbl_output_dir_default", lang));
    m_outputDirEdit->setText(m_config.outputDirectory);
    m_outputDirEdit->setToolTip(trKey("tip_output_dir", lang));
    outDirRow->addWidget(m_outputDirEdit);

    auto *browseBtn = new QPushButton(QIcon::fromTheme("document-open-symbolic"), trKey("btn_browse", lang), genWidget);
    connect(browseBtn, &QPushButton::clicked, this, [this]() {
        const QString lang = currentLanguage();
        QString initial = m_config.outputDirectory.isEmpty() ? QDir::homePath() : m_config.outputDirectory;
        QString dir = QFileDialog::getExistingDirectory(this, trKey("lbl_output_dir", lang), initial);
        if (!dir.isEmpty()) {
            m_config.outputDirectory = dir;
            m_outputDirEdit->setText(dir);
            saveSettings();
        }
    });
    outDirRow->addWidget(browseBtn);

    auto *resetBtn = new QPushButton(QIcon::fromTheme("edit-clear-symbolic"), trKey("btn_reset", lang), genWidget);
    connect(resetBtn, &QPushButton::clicked, this, [this]() {
        m_config.outputDirectory = "";
        m_outputDirEdit->clear();
        saveSettings();
    });
    outDirRow->addWidget(resetBtn);

    genLayout->addLayout(outDirRow);

    // Output Naming Mode selector (Issue #1)
    auto *namingRow = new QHBoxLayout();
    auto *namingLabel = new QLabel(QString("<b>%1</b>").arg(trKey("lbl_naming_mode", lang)), genWidget);
    namingLabel->setToolTip(trKey("tip_naming_mode", lang));
    namingRow->addWidget(namingLabel);

    m_namingModeCombo = new QComboBox(genWidget);
    namingLabel->setBuddy(m_namingModeCombo);
    m_namingModeCombo->addItem(trKey("opt_naming_replace", lang), "replace");
    m_namingModeCombo->addItem(trKey("opt_naming_append", lang), "append");
    m_namingModeCombo->setToolTip(trKey("tip_naming_mode", lang));
    int namingIdx = m_namingModeCombo->findData(m_config.namingMode);
    m_namingModeCombo->setCurrentIndex(namingIdx >= 0 ? namingIdx : 0);
    connect(m_namingModeCombo, &QComboBox::currentIndexChanged, this, [this](int idx) {
        if (!m_namingModeCombo || idx < 0) return;
        m_config.namingMode = m_namingModeCombo->itemData(idx).toString();
        saveSettings();
    });
    namingRow->addWidget(m_namingModeCombo);
    namingRow->addStretch();
    genLayout->addLayout(namingRow);

    // Move originals to Trash after successful conversion (Issue #2)
    m_deleteOriginalCheck = new QCheckBox(trKey("lbl_delete_original", lang), genWidget);
    m_deleteOriginalCheck->setToolTip(trKey("tip_delete_original", lang));
    m_deleteOriginalCheck->setChecked(m_config.deleteOriginal);
    connect(m_deleteOriginalCheck, &QCheckBox::toggled, this, [this](bool checked) {
        m_config.deleteOriginal = checked;
        saveSettings();
    });
    genLayout->addWidget(m_deleteOriginalCheck);

    // Skip files already matching target extension (Issue #2)
    m_skipSameExtCheck = new QCheckBox(trKey("lbl_skip_same_ext", lang), genWidget);
    m_skipSameExtCheck->setToolTip(trKey("tip_skip_same_ext", lang));
    m_skipSameExtCheck->setChecked(m_config.skipSameExt);
    connect(m_skipSameExtCheck, &QCheckBox::toggled, this, [this](bool checked) {
        m_config.skipSameExt = checked;
        saveSettings();
    });
    genLayout->addWidget(m_skipSameExtCheck);

    // Skip if output file is larger than original (Issue #9)
    m_skipIfLargerCheck = new QCheckBox(trKey("lbl_skip_if_larger", lang), genWidget);
    m_skipIfLargerCheck->setToolTip(trKey("tip_skip_if_larger", lang));
    m_skipIfLargerCheck->setChecked(m_config.skipIfLarger);
    connect(m_skipIfLargerCheck, &QCheckBox::toggled, this, [this](bool checked) {
        m_config.skipIfLarger = checked;
        saveSettings();
    });
    genLayout->addWidget(m_skipIfLargerCheck);

    // Automatically strip EXIF, GPS, and container metadata (Issue #15)
    auto *autoStripCheck = new QCheckBox(trKey("lbl_auto_strip_metadata", lang), genWidget);
    autoStripCheck->setObjectName(QStringLiteral("autoStripMetadataCheck"));
    autoStripCheck->setToolTip(trKey("tip_auto_strip_metadata", lang));
    autoStripCheck->setChecked(m_config.autoStripMetadata);
    connect(autoStripCheck, &QCheckBox::toggled, this, [this](bool checked) {
        m_config.autoStripMetadata = checked;
        saveSettings();
    });
    genLayout->addWidget(autoStripCheck);

    // Policy when format conversion output is larger (Issue #18)
    auto *largerPolicyRow = new QHBoxLayout();
    auto *largerPolicyLabel = new QLabel(QString("<b>%1</b>").arg(trKey("lbl_larger_convert_policy", lang)), genWidget);
    largerPolicyLabel->setToolTip(trKey("tip_larger_convert_policy", lang));
    largerPolicyRow->addWidget(largerPolicyLabel);

    auto *largerPolicyCombo = new QComboBox(genWidget);
    largerPolicyCombo->setObjectName(QStringLiteral("largerConvertPolicyCombo"));
    largerPolicyLabel->setBuddy(largerPolicyCombo);
    largerPolicyCombo->addItem(trKey("opt_larger_ask", lang), QStringLiteral("ask"));
    largerPolicyCombo->addItem(trKey("opt_larger_keep", lang), QStringLiteral("keep"));
    largerPolicyCombo->addItem(trKey("opt_larger_skip", lang), QStringLiteral("skip"));
    largerPolicyCombo->setToolTip(trKey("tip_larger_convert_policy", lang));
    const int largerIdx = largerPolicyCombo->findData(m_config.largerConvertPolicy);
    largerPolicyCombo->setCurrentIndex(largerIdx >= 0 ? largerIdx : 0);
    connect(largerPolicyCombo, &QComboBox::currentIndexChanged, this, [this, largerPolicyCombo](int idx) {
        if (!largerPolicyCombo || idx < 0) return;
        m_config.largerConvertPolicy = largerPolicyCombo->itemData(idx).toString();
        saveSettings();
    });
    largerPolicyRow->addWidget(largerPolicyCombo);
    largerPolicyRow->addStretch();
    genLayout->addLayout(largerPolicyRow);

    // Configurable Discord target size (Issue #7)
    auto *discordRow = new QHBoxLayout();
    auto *discordLabel = new QLabel(QString("<b>%1</b>").arg(trKey("lbl_discord_target_size", lang)), genWidget);
    discordLabel->setToolTip(trKey("tip_discord_target_size", lang));
    discordRow->addWidget(discordLabel);

    auto *discordTargetEdit = new QLineEdit(genWidget);
    discordTargetEdit->setObjectName(QStringLiteral("discordTargetSizeEdit"));
    discordLabel->setBuddy(discordTargetEdit);
    discordTargetEdit->setPlaceholderText(QStringLiteral("10MB"));
    discordTargetEdit->setText(m_config.discordTargetSize);
    discordTargetEdit->setToolTip(trKey("tip_discord_target_size", lang));
    discordTargetEdit->setMaximumWidth(140);
    connect(discordTargetEdit, &QLineEdit::textEdited, this, [this](const QString &text) {
        const QString trimmed = text.trimmed();
        if (isValidDiscordTargetSize(trimmed) && m_config.discordTargetSize != trimmed) {
            m_config.discordTargetSize = trimmed;
            saveSettings();
        }
    });
    connect(discordTargetEdit, &QLineEdit::editingFinished, this, [this, discordTargetEdit]() {
        if (!discordTargetEdit) return;
        const QString trimmed = discordTargetEdit->text().trimmed();
        if (trimmed.isEmpty()) {
            const QString defVal = QStringLiteral("10MB");
            {
                const QSignalBlocker blocker(discordTargetEdit);
                discordTargetEdit->setText(defVal);
            }
            if (m_config.discordTargetSize != defVal) {
                m_config.discordTargetSize = defVal;
                saveSettings();
            }
            return;
        }
        if (isValidDiscordTargetSize(trimmed)) {
            if (discordTargetEdit->text() != trimmed) {
                const QSignalBlocker blocker(discordTargetEdit);
                discordTargetEdit->setText(trimmed);
            }
            if (m_config.discordTargetSize != trimmed) {
                m_config.discordTargetSize = trimmed;
                saveSettings();
            }
        } else {
            const QSignalBlocker blocker(discordTargetEdit);
            discordTargetEdit->setText(m_config.discordTargetSize);
        }
    });
    discordRow->addWidget(discordTargetEdit);
    discordRow->addStretch();
    genLayout->addLayout(discordRow);

    auto *revertRow = new QHBoxLayout();
    revertRow->addStretch();
    auto *revertDefaultsBtn = new QPushButton(
        QIcon::fromTheme("edit-undo-symbolic"),
        trKey("btn_revert_defaults", lang),
        genWidget
    );
    QPointer<QCheckBox> autoStripPtr(autoStripCheck);
    QPointer<QComboBox> largerPolicyPtr(largerPolicyCombo);
    QPointer<QLineEdit> discordTargetPtr(discordTargetEdit);
    connect(revertDefaultsBtn, &QPushButton::clicked, this, [this, revertDefaultsBtn, autoStripPtr, largerPolicyPtr, discordTargetPtr]() {
        const QString activeLang = currentLanguage();
        auto reply = QMessageBox::question(
            this,
            trKey("btn_revert_defaults", activeLang),
            trKey("msg_revert_defaults_confirm", activeLang),
            QMessageBox::Yes | QMessageBox::No
        );
        if (reply != QMessageBox::Yes) {
            return;
        }
        const QString prevLang = activeLang;
        const int prevTab = m_rootTabWidget ? m_rootTabWidget->currentIndex() : 0;
        QPointer<QPushButton> btnPtr(revertDefaultsBtn);
        if (btnPtr) {
            btnPtr->setEnabled(false);
        }
        m_config.resetDefaults();
        saveSettingsNowWithCallback([this, prevLang, prevTab, btnPtr, autoStripPtr, largerPolicyPtr, discordTargetPtr](bool ok) {
            if (btnPtr) {
                btnPtr->setEnabled(true);
            }
            if (m_isClosing || !ok) {
                return;
            }
            if (currentLanguage() != prevLang) {
                setupUi();
                if (m_rootTabWidget && prevTab >= 0 && prevTab < m_rootTabWidget->count()) {
                    m_rootTabWidget->setCurrentIndex(prevTab);
                }
            } else {
                applyConfigToUi();
                if (autoStripPtr) {
                    const QSignalBlocker blocker(autoStripPtr);
                    autoStripPtr->setChecked(m_config.autoStripMetadata);
                }
                if (largerPolicyPtr) {
                    const QSignalBlocker blocker(largerPolicyPtr);
                    const int idx = largerPolicyPtr->findData(m_config.largerConvertPolicy);
                    largerPolicyPtr->setCurrentIndex(idx >= 0 ? idx : 0);
                }
                if (discordTargetPtr) {
                    const QSignalBlocker blocker(discordTargetPtr);
                    discordTargetPtr->setText(m_config.discordTargetSize);
                }
            }
            QMessageBox::information(
                this,
                trKey("btn_revert_defaults", currentLanguage()),
                trKey("msg_revert_defaults_ok", currentLanguage())
            );
        });
    });
    revertRow->addWidget(revertDefaultsBtn);
    genLayout->addLayout(revertRow);

    layout->addWidget(createCard(trKey("card_general_settings", lang), genWidget));

    // --- Card 2: Active Process Monitor (P3-11) ---
    auto *monitorWidget = new QWidget(container);
    auto *monitorLayout = new QVBoxLayout(monitorWidget);
    monitorLayout->setContentsMargins(4, 4, 4, 4);
    monitorLayout->setSpacing(10);

    auto *statusRow = new QHBoxLayout();
    m_processStatusLabel = new QLabel(monitorWidget);
    m_processStatusLabel->setStyleSheet("font-size: 1.0em;");
    statusRow->addWidget(m_processStatusLabel);
    statusRow->addStretch();

    m_pauseResumeProcessBtn = new QPushButton(
        QIcon::fromTheme("media-playback-pause-symbolic"),
        trKey("btn_pause_process", lang),
        monitorWidget
    );
    m_pauseResumeProcessBtn->setEnabled(false);
    connect(m_pauseResumeProcessBtn, &QPushButton::clicked, this, [this]() {
        const QString lang = currentLanguage();
        const QString flag = m_activeProcessPaused ? "--resume" : "--pause";
        const QString titleKey = m_activeProcessPaused ? "btn_resume_process" : "btn_pause_process";
        runKonvertCommandAsync(m_pauseResumeProcessBtn, {flag}, [this, lang, titleKey](bool ok, const QString &out) {
            if (!ok && !out.isEmpty()) {
                QMessageBox::warning(this, trKey(titleKey, lang), out);
            }
            updateProcessMonitor(true);
        });
    });
    statusRow->addWidget(m_pauseResumeProcessBtn);

    m_cancelProcessBtn = new QPushButton(QIcon::fromTheme("process-stop-symbolic"), trKey("btn_cancel_process", lang), monitorWidget);
    m_cancelProcessBtn->setEnabled(false);
    connect(m_cancelProcessBtn, &QPushButton::clicked, this, [this]() {
        const QString lang = currentLanguage();
        runKonvertCommandAsync(m_cancelProcessBtn, {"--cancel"}, [this, lang](bool ok, const QString &out) {
            if (!out.isEmpty()) {
                if (ok) {
                    QMessageBox::information(this, trKey("btn_cancel_process", lang), out);
                } else {
                    QMessageBox::warning(this, trKey("btn_cancel_process", lang), out);
                }
            }
            updateProcessMonitor(true);
            loadHistoryData();
        });
    });
    statusRow->addWidget(m_cancelProcessBtn);
    monitorLayout->addLayout(statusRow);
    layout->addWidget(createCard(trKey("card_process_monitor", lang), monitorWidget));

    // --- Card 3: Desktop Integration & System Dependencies (P3-9) ---
    auto *deskWidget = new QWidget(container);
    auto *deskLayout = new QVBoxLayout(deskWidget);
    deskLayout->setContentsMargins(4, 4, 4, 4);
    deskLayout->setSpacing(10);

    auto *deskDesc = new QLabel(trKey("msg_desk_desc", lang), deskWidget);
    deskDesc->setWordWrap(true);
    deskLayout->addWidget(deskDesc);

    auto *btnRow = new QHBoxLayout();
    auto *installBtn = new QPushButton(QIcon::fromTheme("system-software-install-symbolic"), trKey("btn_install_integration", lang), deskWidget);
    connect(installBtn, &QPushButton::clicked, this, [this, installBtn]() {
        const QString lang = currentLanguage();
        runKonvertCommandAsync(installBtn, {"--install-all"}, [this, lang](bool ok, const QString &out) {
            if (ok) {
                m_missingManagers.clear();
                updateIntegrationBanner();
                QString msg = out.isEmpty() ? trKey("msg_install_ok", lang) : out;
                QMessageBox::information(this, trKey("btn_install_integration", lang), msg);
            } else {
                QString msg = out.isEmpty() ? trKey("msg_install_fail", lang) : out;
                QMessageBox::warning(this, trKey("btn_install_integration", lang), msg);
            }
        });
    });
    btnRow->addWidget(installBtn);

    auto *uninstallBtn = new QPushButton(QIcon::fromTheme("edit-delete-symbolic"), trKey("btn_uninstall_integration", lang), deskWidget);
    connect(uninstallBtn, &QPushButton::clicked, this, [this, uninstallBtn]() {
        const QString lang = currentLanguage();
        auto reply = QMessageBox::question(
            this,
            trKey("btn_uninstall_integration", lang),
            trKey("msg_uninstall_confirm", lang),
            QMessageBox::Yes | QMessageBox::No
        );
        if (reply == QMessageBox::Yes) {
            runKonvertCommandAsync(uninstallBtn, {"--uninstall-all"}, [this, lang](bool ok, const QString &out) {
                if (ok) {
                    m_integrationBannerDismissed = false;
                    checkIntegrationStatusAsync();
                    QString msg = out.isEmpty() ? trKey("msg_uninstall_ok", lang) : out;
                    QMessageBox::information(this, trKey("btn_uninstall_integration", lang), msg);
                } else {
                    QString msg = out.isEmpty() ? trKey("msg_uninstall_fail", lang) : out;
                    QMessageBox::warning(this, trKey("btn_uninstall_integration", lang), msg);
                }
            });
        }
    });
    btnRow->addWidget(uninstallBtn);

    auto *checkDepsBtn = new QPushButton(QIcon::fromTheme("system-run-symbolic"), trKey("btn_check_deps", lang), deskWidget);
    connect(checkDepsBtn, &QPushButton::clicked, this, [this, checkDepsBtn, lang]() {
        runKonvertCommandAsync(checkDepsBtn, {"--doctor"}, [this, lang](bool, const QString &out) {
            QString text = out.isEmpty() ? trKey("msg_doctor_fail", lang) : out;
            if (m_depsStatusEdit) {
                m_depsStatusEdit->setPlainText(text);
                m_depsStatusEdit->setVisible(true);
            }
        });
    });
    btnRow->addWidget(checkDepsBtn);
    btnRow->addStretch();
    deskLayout->addLayout(btnRow);

    // Dolphin Menu Placement & Pinning (v0.6.0)
    auto *dolphinRow = new QHBoxLayout();
    auto *dolphinLbl = new QLabel(QString("<b>%1</b>").arg(trKey("lbl_dolphin_placement", lang)), deskWidget);
    dolphinLbl->setToolTip(trKey("tip_dolphin_placement", lang));
    dolphinRow->addWidget(dolphinLbl);

    m_dolphinTopLevelCombo = new QComboBox(deskWidget);
    dolphinLbl->setBuddy(m_dolphinTopLevelCombo);
    m_dolphinTopLevelCombo->addItem(trKey("opt_dolphin_top_level", lang), true);
    m_dolphinTopLevelCombo->addItem(trKey("opt_dolphin_submenu", lang), false);
    m_dolphinTopLevelCombo->setToolTip(trKey("tip_dolphin_placement", lang));
    const int placementIdx = m_dolphinTopLevelCombo->findData(m_config.dolphinTopLevel);
    m_dolphinTopLevelCombo->setCurrentIndex(placementIdx >= 0 ? placementIdx : 0);
    connect(m_dolphinTopLevelCombo, &QComboBox::currentIndexChanged, this, [this](int idx) {
        if (!m_dolphinTopLevelCombo || idx < 0) return;
        m_config.dolphinTopLevel = m_dolphinTopLevelCombo->itemData(idx).toBool();
        saveSettings();
    });
    dolphinRow->addWidget(m_dolphinTopLevelCombo);
    dolphinRow->addStretch();
    deskLayout->addLayout(dolphinRow);

    m_dolphinFlatMenuCheck = new QCheckBox(trKey("lbl_dolphin_flat_menu", lang), deskWidget);
    m_dolphinFlatMenuCheck->setToolTip(trKey("tip_dolphin_flat_menu", lang));
    m_dolphinFlatMenuCheck->setChecked(m_config.dolphinFlatMenu);
    connect(m_dolphinFlatMenuCheck, &QCheckBox::toggled, this, [this](bool checked) {
        m_config.dolphinFlatMenu = checked;
        saveSettings();
    });
    deskLayout->addWidget(m_dolphinFlatMenuCheck);

    auto *pinRow = new QHBoxLayout();
    auto *pinBtn = new QPushButton(
        QIcon::fromTheme("pin-symbolic", QIcon::fromTheme("bookmark-new-symbolic")),
        trKey("btn_pin_actions", lang),
        deskWidget
    );
    connect(pinBtn, &QPushButton::clicked, this, [this]() {
        const QString activeLang = currentLanguage();
        QDialog dlg(this);
        dlg.setWindowTitle(trKey("dlg_pin_actions_title", activeLang));
        dlg.resize(440, 460);

        auto *dlgLayout = new QVBoxLayout(&dlg);

        QList<QCheckBox*> pinChecks;
        if (m_config.enabledActions.isEmpty()) {
            auto *emptyLbl = new QLabel(trKey("dlg_pin_actions_empty", activeLang), &dlg);
            emptyLbl->setWordWrap(true);
            dlgLayout->addWidget(emptyLbl);
            dlgLayout->addStretch();
        } else {
            auto *descLbl = new QLabel(trKey("dlg_pin_actions_desc", activeLang), &dlg);
            descLbl->setWordWrap(true);
            dlgLayout->addWidget(descLbl);

            auto *pinScroll = new QScrollArea(&dlg);
            pinScroll->setWidgetResizable(true);
            auto *listWidget = new QWidget(pinScroll);
            auto *listLayout = new QVBoxLayout(listWidget);
            listLayout->setSpacing(6);

            for (const QString &id : m_config.enabledActions) {
                auto *cb = new QCheckBox(AppTranslator::trActionLabel(id, activeLang), listWidget);
                cb->setProperty("actionId", id);
                cb->setToolTip(AppTranslator::trActionDesc(id, activeLang));
                cb->setChecked(m_config.pinnedActions.contains(id));
                listLayout->addWidget(cb);
                pinChecks.append(cb);
            }
            listLayout->addStretch();
            pinScroll->setWidget(listWidget);
            dlgLayout->addWidget(pinScroll, 1);
        }

        auto *buttonBox = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dlg);
        connect(buttonBox, &QDialogButtonBox::accepted, &dlg, &QDialog::accept);
        connect(buttonBox, &QDialogButtonBox::rejected, &dlg, &QDialog::reject);
        dlgLayout->addWidget(buttonBox);

        if (dlg.exec() == QDialog::Accepted && !pinChecks.isEmpty()) {
            QStringList pinned;
            for (QCheckBox *cb : pinChecks) {
                if (cb->isChecked()) {
                    pinned.append(cb->property("actionId").toString());
                }
            }
            m_config.pinnedActions = pinned;
            saveSettings();
        }
    });
    pinRow->addWidget(pinBtn);
    pinRow->addStretch();
    deskLayout->addLayout(pinRow);

    m_depsStatusEdit = new QPlainTextEdit(deskWidget);
    m_depsStatusEdit->setReadOnly(true);
    m_depsStatusEdit->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
    m_depsStatusEdit->setLineWrapMode(QPlainTextEdit::WidgetWidth);
    m_depsStatusEdit->setMinimumHeight(180);
    m_depsStatusEdit->setMaximumHeight(320);
    m_depsStatusEdit->setStyleSheet("QPlainTextEdit { background: palette(base); border: none; border-radius: 6px; padding: 8px; }");
    m_depsStatusEdit->setVisible(false);
    deskLayout->addWidget(m_depsStatusEdit);

    layout->addWidget(createCard(trKey("card_desktop_integration", lang), deskWidget));

    layout->addStretch();
    scroll->setWidget(container);

    updateProcessMonitor(true);
    return scroll;
}

