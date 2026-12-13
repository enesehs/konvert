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
#define KONVERT_APP_VERSION "v0.6.0"
#endif

#include "mainwindow_helpers.h"

static bool normalizeValidAudioBitrate(const QString &raw, QString &normalizedOut) {
    const QString trimmed = raw.trimmed().toLower();
    if (trimmed.isEmpty()) {
        return false;
    }
    if (trimmed.endsWith(QLatin1Char('k'))) {
        bool ok = false;
        const double val = trimmed.left(trimmed.size() - 1).toDouble(&ok);
        if (ok && std::isfinite(val) && val > 0.0 && val <= 1024.0) {
            normalizedOut = trimmed;
            return true;
        }
        return false;
    }
    if (trimmed.endsWith(QLatin1Char('m'))) {
        bool ok = false;
        const double val = trimmed.left(trimmed.size() - 1).toDouble(&ok);
        if (ok && std::isfinite(val) && val > 0.0 && val <= 10.0) {
            normalizedOut = trimmed;
            return true;
        }
        return false;
    }
    return false;
}

QWidget* MainWindow::createConvertTab() {
    const QString lang = currentLanguage();
    auto *container = new QWidget(this);
    auto *layout = new QVBoxLayout(container);
    layout->setContentsMargins(8, 8, 8, 8);
    layout->setSpacing(8);

    auto *catTabs = new QTabWidget(container);
    catTabs->setDocumentMode(true);
    catTabs->setStyleSheet("QTabWidget::pane { border: none; }");

    catTabs->addTab(createPhotosTab(), trKey("cat_photos", lang));
    catTabs->addTab(createVideosTab(), trKey("cat_videos", lang));
    catTabs->addTab(createMusicTab(), trKey("cat_music", lang));
    catTabs->addTab(createDocumentsTab(), trKey("cat_documents", lang));

    layout->addWidget(catTabs);
    return container;
}

QWidget* MainWindow::createPhotosTab() {
    const QString lang = currentLanguage();
    auto *scroll = new QScrollArea(this);
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);

    auto *container = new QWidget();
    auto *layout = new QVBoxLayout(container);
    layout->setContentsMargins(12, 12, 12, 12);

    // Card 1: Context Menu Toggles
    auto *actionsWidget = new QWidget(container);
    auto *actionsGrid = new QGridLayout(actionsWidget);
    actionsGrid->setContentsMargins(0, 0, 0, 0);
    actionsGrid->setSpacing(10);

    actionsGrid->addWidget(createActionCheckBox(
        "compress_photo",
        AppTranslator::trActionLabel("compress_photo", lang),
        AppTranslator::trActionDesc("compress_photo", lang),
        "konvert-compress",
        actionsWidget
    ), 0, 0, 1, 2);

    actionsGrid->addWidget(createActionCheckBox(
        "to_webp",
        AppTranslator::trActionLabel("to_webp", lang),
        AppTranslator::trActionDesc("to_webp", lang),
        "konvert-image",
        actionsWidget
    ), 1, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "to_png",
        AppTranslator::trActionLabel("to_png", lang),
        AppTranslator::trActionDesc("to_png", lang),
        "konvert-image",
        actionsWidget
    ), 1, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "to_jpg",
        AppTranslator::trActionLabel("to_jpg", lang),
        AppTranslator::trActionDesc("to_jpg", lang),
        "konvert-image",
        actionsWidget
    ), 2, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "to_svg",
        AppTranslator::trActionLabel("to_svg", lang),
        AppTranslator::trActionDesc("to_svg", lang),
        "konvert-image",
        actionsWidget
    ), 2, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "to_ico",
        AppTranslator::trActionLabel("to_ico", lang),
        AppTranslator::trActionDesc("to_ico", lang),
        "konvert-image",
        actionsWidget
    ), 3, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "to_heic",
        AppTranslator::trActionLabel("to_heic", lang),
        AppTranslator::trActionDesc("to_heic", lang),
        "konvert-image",
        actionsWidget
    ), 3, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "to_bmp",
        AppTranslator::trActionLabel("to_bmp", lang),
        AppTranslator::trActionDesc("to_bmp", lang),
        "konvert-image",
        actionsWidget
    ), 4, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "to_avif",
        AppTranslator::trActionLabel("to_avif", lang),
        AppTranslator::trActionDesc("to_avif", lang),
        "konvert-image",
        actionsWidget
    ), 4, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "to_jxl",
        AppTranslator::trActionLabel("to_jxl", lang),
        AppTranslator::trActionDesc("to_jxl", lang),
        "konvert-image",
        actionsWidget
    ), 5, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "to_jxl_lossless",
        AppTranslator::trActionLabel("to_jxl_lossless", lang),
        AppTranslator::trActionDesc("to_jxl_lossless", lang),
        "konvert-image",
        actionsWidget
    ), 5, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "merge_to_pdf",
        AppTranslator::trActionLabel("merge_to_pdf", lang),
        AppTranslator::trActionDesc("merge_to_pdf", lang),
        "konvert-layers",
        actionsWidget
    ), 6, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "strip_metadata",
        AppTranslator::trActionLabel("strip_metadata", lang),
        AppTranslator::trActionDesc("strip_metadata", lang),
        "konvert-shield",
        actionsWidget
    ), 6, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "resize_50",
        AppTranslator::trActionLabel("resize_50", lang),
        AppTranslator::trActionDesc("resize_50", lang),
        "konvert-scaling",
        actionsWidget
    ), 7, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "resize_1080p",
        AppTranslator::trActionLabel("resize_1080p", lang),
        AppTranslator::trActionDesc("resize_1080p", lang),
        "konvert-monitor",
        actionsWidget
    ), 7, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "web_opt",
        AppTranslator::trActionLabel("web_opt", lang),
        AppTranslator::trActionDesc("web_opt", lang),
        "konvert-globe",
        actionsWidget
    ), 8, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "discord_20mb_photo",
        AppTranslator::trActionLabel("discord_20mb_photo", lang),
        AppTranslator::trActionDesc("discord_20mb_photo", lang),
        "konvert-mail",
        actionsWidget
    ), 8, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "email_25mb_photo",
        AppTranslator::trActionLabel("email_25mb_photo", lang),
        AppTranslator::trActionDesc("email_25mb_photo", lang),
        "konvert-mail",
        actionsWidget
    ), 9, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "decode_qr",
        AppTranslator::trActionLabel("decode_qr", lang),
        AppTranslator::trActionDesc("decode_qr", lang),
        "konvert-shield",
        actionsWidget
    ), 9, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "rotate_90",
        AppTranslator::trActionLabel("rotate_90", lang),
        AppTranslator::trActionDesc("rotate_90", lang),
        "konvert-scaling",
        actionsWidget
    ), 10, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "rotate_270",
        AppTranslator::trActionLabel("rotate_270", lang),
        AppTranslator::trActionDesc("rotate_270", lang),
        "konvert-scaling",
        actionsWidget
    ), 10, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "rotate_180",
        AppTranslator::trActionLabel("rotate_180", lang),
        AppTranslator::trActionDesc("rotate_180", lang),
        "konvert-scaling",
        actionsWidget
    ), 11, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "flip_h",
        AppTranslator::trActionLabel("flip_h", lang),
        AppTranslator::trActionDesc("flip_h", lang),
        "konvert-scaling",
        actionsWidget
    ), 11, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "flip_v",
        AppTranslator::trActionLabel("flip_v", lang),
        AppTranslator::trActionDesc("flip_v", lang),
        "konvert-scaling",
        actionsWidget
    ), 12, 0);

    layout->addWidget(createCard(trKey("card_actions", lang), actionsWidget));

    // Card 2: Quality & Compression
    auto *qualityWidget = new QWidget(container);
    auto *qualityLayout = new QVBoxLayout(qualityWidget);
    qualityLayout->setContentsMargins(0, 0, 0, 0);

    auto *sliderRow = new QHBoxLayout();
    auto *sliderLabel = new QLabel(trKey("lbl_photo_quality", lang), qualityWidget);
    sliderLabel->setToolTip(trKey("tip_photo_quality", lang));
    sliderRow->addWidget(sliderLabel);

    m_photoQualitySlider = new QSlider(Qt::Horizontal, qualityWidget);
    sliderLabel->setBuddy(m_photoQualitySlider);
    m_photoQualitySlider->setRange(1, 100);
    m_photoQualitySlider->setValue(m_config.imageQuality);
    m_photoQualitySlider->setToolTip("1-100");

    m_photoQualityLabel = new QLabel(QString("%1%").arg(m_config.imageQuality), qualityWidget);
    m_photoQualityLabel->setFixedWidth(40);

    connect(m_photoQualitySlider, &QSlider::valueChanged, this, [this](int val) {
        m_photoQualityLabel->setText(QString("%1%").arg(val));
        m_config.imageQuality = val;
        saveSettings();
    });

    sliderRow->addWidget(m_photoQualitySlider);
    sliderRow->addWidget(m_photoQualityLabel);
    qualityLayout->addLayout(sliderRow);

    m_photoLosslessCheck = new QCheckBox(trKey("lbl_lossless_photo", lang), qualityWidget);
    m_photoLosslessCheck->setToolTip(trKey("tip_lossless_photo", lang));
    m_photoLosslessCheck->setChecked(m_config.imageLossless);
    if (m_photoQualitySlider) {
        m_photoQualitySlider->setEnabled(!m_config.imageLossless);
    }
    connect(m_photoLosslessCheck, &QCheckBox::toggled, this, [this](bool checked) {
        m_config.imageLossless = checked;
        if (m_photoQualitySlider) {
            m_photoQualitySlider->setEnabled(!checked);
        }
        saveSettings();
    });
    qualityLayout->addWidget(m_photoLosslessCheck);

    layout->addWidget(createCard(trKey("card_photo_comp", lang), qualityWidget));
    layout->addStretch();

    scroll->setWidget(container);
    return scroll;
}

QWidget* MainWindow::createVideosTab() {
    const QString lang = currentLanguage();
    auto *scroll = new QScrollArea(this);
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);

    auto *container = new QWidget();
    auto *layout = new QVBoxLayout(container);
    layout->setContentsMargins(12, 12, 12, 12);

    // Card 1: Context Menu Toggles
    auto *actionsWidget = new QWidget(container);
    auto *actionsGrid = new QGridLayout(actionsWidget);
    actionsGrid->setContentsMargins(0, 0, 0, 0);
    actionsGrid->setSpacing(10);

    actionsGrid->addWidget(createActionCheckBox(
        "compress_video",
        AppTranslator::trActionLabel("compress_video", lang),
        AppTranslator::trActionDesc("compress_video", lang),
        "konvert-compress",
        actionsWidget
    ), 0, 0, 1, 2);

    actionsGrid->addWidget(createActionCheckBox(
        "to_mp4",
        AppTranslator::trActionLabel("to_mp4", lang),
        AppTranslator::trActionDesc("to_mp4", lang),
        "konvert-video",
        actionsWidget
    ), 1, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "to_mkv",
        AppTranslator::trActionLabel("to_mkv", lang),
        AppTranslator::trActionDesc("to_mkv", lang),
        "konvert-video",
        actionsWidget
    ), 1, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "to_webm",
        AppTranslator::trActionLabel("to_webm", lang),
        AppTranslator::trActionDesc("to_webm", lang),
        "konvert-video",
        actionsWidget
    ), 2, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "to_av1",
        AppTranslator::trActionLabel("to_av1", lang),
        AppTranslator::trActionDesc("to_av1", lang),
        "konvert-video",
        actionsWidget
    ), 2, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "to_gif",
        AppTranslator::trActionLabel("to_gif", lang),
        AppTranslator::trActionDesc("to_gif", lang),
        "konvert-video",
        actionsWidget
    ), 3, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "extract_audio",
        AppTranslator::trActionLabel("extract_audio", lang),
        AppTranslator::trActionDesc("extract_audio", lang),
        "konvert-audio",
        actionsWidget
    ), 3, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "discord_20mb_video",
        AppTranslator::trActionLabel("discord_20mb_video", lang),
        AppTranslator::trActionDesc("discord_20mb_video", lang),
        "konvert-mail",
        actionsWidget
    ), 4, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "email_25mb_video",
        AppTranslator::trActionLabel("email_25mb_video", lang),
        AppTranslator::trActionDesc("email_25mb_video", lang),
        "konvert-mail",
        actionsWidget
    ), 4, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "strip_metadata_video",
        AppTranslator::trActionLabel("strip_metadata_video", lang),
        AppTranslator::trActionDesc("strip_metadata_video", lang),
        "konvert-shield",
        actionsWidget
    ), 5, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "extract_frames",
        AppTranslator::trActionLabel("extract_frames", lang),
        AppTranslator::trActionDesc("extract_frames", lang),
        "konvert-folder",
        actionsWidget
    ), 5, 1);

    actionsGrid->addWidget(createActionCheckBox(
        "to_3gp",
        AppTranslator::trActionLabel("to_3gp", lang),
        AppTranslator::trActionDesc("to_3gp", lang),
        "konvert-video",
        actionsWidget
    ), 6, 0);

    actionsGrid->addWidget(createActionCheckBox(
        "remove_audio",
        AppTranslator::trActionLabel("remove_audio", lang),
        AppTranslator::trActionDesc("remove_audio", lang),
        "konvert-video",
        actionsWidget
    ), 6, 1);

    layout->addWidget(createCard(trKey("card_actions", lang), actionsWidget));

    // Card 2: Video Compression
    auto *compWidget = new QWidget(container);
    auto *compLayout = new QVBoxLayout(compWidget);
    compLayout->setContentsMargins(0, 0, 0, 0);

    auto *crfRow = new QHBoxLayout();
    auto *crfLabel = new QLabel(trKey("lbl_video_crf", lang), compWidget);
    crfLabel->setToolTip(trKey("tip_video_crf", lang));
    crfRow->addWidget(crfLabel);

    m_videoCrfSlider = new QSlider(Qt::Horizontal, compWidget);
    crfLabel->setBuddy(m_videoCrfSlider);
    m_videoCrfSlider->setRange(0, 51);
    m_videoCrfSlider->setValue(m_config.videoCrf);
    m_videoCrfSlider->setToolTip("CRF (0-51)");
    m_videoCrfLabel = new QLabel(QString::number(m_config.videoCrf), compWidget);
    m_videoCrfLabel->setFixedWidth(30);

    connect(m_videoCrfSlider, &QSlider::valueChanged, this, [this](int val) {
        m_videoCrfLabel->setText(QString::number(val));
        m_config.videoCrf = val;
        saveSettings();
    });

    crfRow->addWidget(m_videoCrfSlider);
    crfRow->addWidget(m_videoCrfLabel);
    compLayout->addLayout(crfRow);

    auto *presetRow = new QHBoxLayout();
    auto *presetLabel = new QLabel(trKey("lbl_video_preset", lang), compWidget);
    presetLabel->setToolTip(trKey("tip_video_preset", lang));
    presetRow->addWidget(presetLabel);

    m_videoPresetCombo = new QComboBox(compWidget);
    presetLabel->setBuddy(m_videoPresetCombo);
    m_videoPresetCombo->addItems({"ultrafast", "superfast", "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow", "placebo"});
    if (m_videoPresetCombo->findText(m_config.videoPreset) < 0 && !m_config.videoPreset.isEmpty()) {
        m_videoPresetCombo->addItem(m_config.videoPreset);
    }
    m_videoPresetCombo->setCurrentText(m_config.videoPreset);
    connect(m_videoPresetCombo, &QComboBox::currentTextChanged, this, [this](const QString &text) {
        m_config.videoPreset = text;
        saveSettings();
    });
    presetRow->addWidget(m_videoPresetCombo);
    compLayout->addLayout(presetRow);

    auto *hwaccelRow = new QHBoxLayout();
    auto *hwaccelLabel = new QLabel(trKey("lbl_video_hwaccel", lang), compWidget);
    hwaccelLabel->setToolTip(trKey("tip_video_hwaccel", lang));
    hwaccelRow->addWidget(hwaccelLabel);

    m_videoHwaccelCombo = new QComboBox(compWidget);
    hwaccelLabel->setBuddy(m_videoHwaccelCombo);
    m_videoHwaccelCombo->addItem(trKey("hwaccel_auto", lang), "auto");
    m_videoHwaccelCombo->addItem("NVIDIA NVENC", "nvenc");
    m_videoHwaccelCombo->addItem("VA-API (Intel / AMD)", "vaapi");
    m_videoHwaccelCombo->addItem(trKey("hwaccel_none", lang), "none");
    m_videoHwaccelCombo->addItem(QStringLiteral("CPU"), "cpu");

    const QString configuredHwaccel = m_config.videoHwaccel.trimmed().toLower();
    int hwIdx = m_videoHwaccelCombo->findData(configuredHwaccel);
    if (hwIdx < 0 && !configuredHwaccel.isEmpty()) {
        m_videoHwaccelCombo->addItem(configuredHwaccel, configuredHwaccel);
        hwIdx = m_videoHwaccelCombo->findData(configuredHwaccel);
    }
    m_videoHwaccelCombo->setCurrentIndex(hwIdx >= 0 ? hwIdx : 0);
    connect(m_videoHwaccelCombo, QOverload<int>::of(&QComboBox::currentIndexChanged), this, [this](int idx) {
        m_config.videoHwaccel = m_videoHwaccelCombo->itemData(idx).toString();
        saveSettings();
    });
    hwaccelRow->addWidget(m_videoHwaccelCombo);
    compLayout->addLayout(hwaccelRow);

    m_videoLosslessCheck = new QCheckBox(trKey("lbl_video_lossless", lang), compWidget);
    m_videoLosslessCheck->setToolTip(trKey("tip_video_lossless", lang));
    m_videoLosslessCheck->setChecked(m_config.videoLossless);
    if (m_videoCrfSlider) {
        m_videoCrfSlider->setEnabled(!m_config.videoLossless);
    }
    m_videoLosslessWarnLabel = new QLabel(
        trKey("warn_video_lossless", lang),
        compWidget
    );
    m_videoLosslessWarnLabel->setWordWrap(true);
    m_videoLosslessWarnLabel->setStyleSheet("color: #d97706; font-size: 0.88em;");
    m_videoLosslessWarnLabel->setVisible(m_config.videoLossless);

    connect(m_videoLosslessCheck, &QCheckBox::toggled, this, [this](bool checked) {
        m_config.videoLossless = checked;
        if (m_videoCrfSlider) {
            m_videoCrfSlider->setEnabled(!checked);
        }
        if (m_videoLosslessWarnLabel) {
            m_videoLosslessWarnLabel->setVisible(checked);
        }
        saveSettings();
    });
    compLayout->addWidget(m_videoLosslessCheck);
    compLayout->addWidget(m_videoLosslessWarnLabel);

    layout->addWidget(createCard(trKey("card_video_comp", lang), compWidget));
    layout->addStretch();

    scroll->setWidget(container);
    return scroll;
}

QWidget* MainWindow::createMusicTab() {
    const QString lang = currentLanguage();
    auto *scroll = new QScrollArea(this);
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);

    auto *container = new QWidget();
    auto *layout = new QVBoxLayout(container);
    layout->setContentsMargins(12, 12, 12, 12);

    // Card 1: Context Menu Toggles
    auto *actionsWidget = new QWidget(container);
    auto *actionsLayout = new QVBoxLayout(actionsWidget);
    actionsLayout->setContentsMargins(0, 0, 0, 0);
    actionsLayout->setSpacing(8);

    actionsLayout->addWidget(createActionCheckBox(
        "to_mp3",
        AppTranslator::trActionLabel("to_mp3", lang),
        AppTranslator::trActionDesc("to_mp3", lang),
        "konvert-audio",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "to_opus",
        AppTranslator::trActionLabel("to_opus", lang),
        AppTranslator::trActionDesc("to_opus", lang),
        "konvert-audio",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "to_flac",
        AppTranslator::trActionLabel("to_flac", lang),
        AppTranslator::trActionDesc("to_flac", lang),
        "konvert-audio",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "to_wav",
        AppTranslator::trActionLabel("to_wav", lang),
        AppTranslator::trActionDesc("to_wav", lang),
        "konvert-audio",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "to_ogg",
        AppTranslator::trActionLabel("to_ogg", lang),
        AppTranslator::trActionDesc("to_ogg", lang),
        "konvert-audio",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "to_aac",
        AppTranslator::trActionLabel("to_aac", lang),
        AppTranslator::trActionDesc("to_aac", lang),
        "konvert-audio",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "to_m4a",
        AppTranslator::trActionLabel("to_m4a", lang),
        AppTranslator::trActionDesc("to_m4a", lang),
        "konvert-audio",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "audio_to_video",
        AppTranslator::trActionLabel("audio_to_video", lang),
        AppTranslator::trActionDesc("audio_to_video", lang),
        "konvert-video",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "normalize_audio",
        AppTranslator::trActionLabel("normalize_audio", lang),
        AppTranslator::trActionDesc("normalize_audio", lang),
        "konvert-audio",
        actionsWidget
    ));

    layout->addWidget(createCard(trKey("card_actions", lang), actionsWidget));

    // Card 2: Audio Settings
    auto *audioWidget = new QWidget(container);
    auto *audioLayout = new QVBoxLayout(audioWidget);
    audioLayout->setContentsMargins(0, 0, 0, 0);

    auto *bitrateRow = new QHBoxLayout();
    auto *bitrateLabel = new QLabel(trKey("lbl_audio_bitrate", lang), audioWidget);
    bitrateLabel->setToolTip(trKey("tip_audio_bitrate", lang));
    bitrateRow->addWidget(bitrateLabel);

    m_audioBitrateCombo = new QComboBox(audioWidget);
    m_audioBitrateCombo->setEditable(true);
    m_audioBitrateCombo->setInsertPolicy(QComboBox::NoInsert);
    bitrateLabel->setBuddy(m_audioBitrateCombo);
    m_audioBitrateCombo->addItems({"96k", "128k", "192k", "256k", "320k"});
    const QString configuredBitrate = m_config.audioBitrate.trimmed().toLower();
    const int bitrateIdx = m_audioBitrateCombo->findText(configuredBitrate);
    if (bitrateIdx >= 0) {
        m_audioBitrateCombo->setCurrentIndex(bitrateIdx);
    } else if (!configuredBitrate.isEmpty()) {
        m_audioBitrateCombo->setEditText(configuredBitrate);
    }
    connect(m_audioBitrateCombo, &QComboBox::currentTextChanged, this, [this](const QString &text) {
        QString normalized;
        if (normalizeValidAudioBitrate(text, normalized)) {
            m_config.audioBitrate = normalized;
            saveSettings();
        }
    });
    if (auto *edit = m_audioBitrateCombo->lineEdit()) {
        connect(edit, &QLineEdit::editingFinished, this, [this]() {
            if (!m_audioBitrateCombo) return;
            const QString raw = m_audioBitrateCombo->currentText().trimmed().toLower();
            QString normalized;
            if (normalizeValidAudioBitrate(raw, normalized)) {
                if (m_audioBitrateCombo->currentText() != normalized) {
                    const QSignalBlocker blocker(m_audioBitrateCombo);
                    m_audioBitrateCombo->setEditText(normalized);
                }
                if (m_config.audioBitrate != normalized) {
                    m_config.audioBitrate = normalized;
                    saveSettings();
                }
            } else {
                bool ok = false;
                const double plainNum = raw.toDouble(&ok);
                if (ok && std::isfinite(plainNum) && plainNum > 0.0 && plainNum <= 1024.0) {
                    normalized = raw + QLatin1Char('k');
                    const QSignalBlocker blocker(m_audioBitrateCombo);
                    m_audioBitrateCombo->setEditText(normalized);
                    m_config.audioBitrate = normalized;
                    saveSettings();
                } else {
                    const QSignalBlocker blocker(m_audioBitrateCombo);
                    m_audioBitrateCombo->setEditText(m_config.audioBitrate);
                }
            }
        });
    }
    bitrateRow->addWidget(m_audioBitrateCombo);
    audioLayout->addLayout(bitrateRow);

    layout->addWidget(createCard(trKey("card_audio_comp", lang), audioWidget));
    layout->addStretch();

    scroll->setWidget(container);
    return scroll;
}

QWidget* MainWindow::createDocumentsTab() {
    const QString lang = currentLanguage();
    auto *scroll = new QScrollArea(this);
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);

    auto *container = new QWidget();
    auto *layout = new QVBoxLayout(container);
    layout->setContentsMargins(12, 12, 12, 12);

    // Card 1: Context Menu Toggles
    auto *actionsWidget = new QWidget(container);
    auto *actionsLayout = new QVBoxLayout(actionsWidget);
    actionsLayout->setContentsMargins(0, 0, 0, 0);
    actionsLayout->setSpacing(8);

    actionsLayout->addWidget(createActionCheckBox(
        "compress_doc",
        AppTranslator::trActionLabel("compress_doc", lang),
        AppTranslator::trActionDesc("compress_doc", lang),
        "konvert-compress",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "udf_to_pdf",
        AppTranslator::trActionLabel("udf_to_pdf", lang),
        AppTranslator::trActionDesc("udf_to_pdf", lang),
        "konvert-document",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "udf_to_txt",
        AppTranslator::trActionLabel("udf_to_txt", lang),
        AppTranslator::trActionDesc("udf_to_txt", lang),
        "konvert-document",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "pdf_to_images",
        AppTranslator::trActionLabel("pdf_to_images", lang),
        AppTranslator::trActionDesc("pdf_to_images", lang),
        "konvert-image",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "docx_to_pdf",
        AppTranslator::trActionLabel("docx_to_pdf", lang),
        AppTranslator::trActionDesc("docx_to_pdf", lang),
        "konvert-document",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "docx_to_txt",
        AppTranslator::trActionLabel("docx_to_txt", lang),
        AppTranslator::trActionDesc("docx_to_txt", lang),
        "konvert-document",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "split_pdf",
        AppTranslator::trActionLabel("split_pdf", lang),
        AppTranslator::trActionDesc("split_pdf", lang),
        "konvert-document",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "merge_pdfs",
        AppTranslator::trActionLabel("merge_pdfs", lang),
        AppTranslator::trActionDesc("merge_pdfs", lang),
        "konvert-layers",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "sub_to_txt",
        AppTranslator::trActionLabel("sub_to_txt", lang),
        AppTranslator::trActionDesc("sub_to_txt", lang),
        "konvert-document",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "sub_to_srt",
        AppTranslator::trActionLabel("sub_to_srt", lang),
        AppTranslator::trActionDesc("sub_to_srt", lang),
        "konvert-document",
        actionsWidget
    ));
    actionsLayout->addWidget(createActionCheckBox(
        "sub_to_vtt",
        AppTranslator::trActionLabel("sub_to_vtt", lang),
        AppTranslator::trActionDesc("sub_to_vtt", lang),
        "konvert-document",
        actionsWidget
    ));

    layout->addWidget(createCard(trKey("card_actions", lang), actionsWidget));

    // Card 2: Document Settings
    auto *docWidget = new QWidget(container);
    auto *docLayout = new QVBoxLayout(docWidget);
    docLayout->setContentsMargins(0, 0, 0, 0);

    auto *dpiRow = new QHBoxLayout();
    auto *dpiLabel = new QLabel(trKey("lbl_pdf_dpi", lang), docWidget);
    dpiLabel->setToolTip(trKey("tip_pdf_dpi", lang));
    dpiRow->addWidget(dpiLabel);

    m_pdfDpiSpin = new QSpinBox(docWidget);
    dpiLabel->setBuddy(m_pdfDpiSpin);
    m_pdfDpiSpin->setRange(36, 1200);
    m_pdfDpiSpin->setValue(m_config.pdfDpi);
    connect(m_pdfDpiSpin, &QSpinBox::valueChanged, this, [this](int val) {
        m_config.pdfDpi = val;
        saveSettings();
    });
    dpiRow->addWidget(m_pdfDpiSpin);
    docLayout->addLayout(dpiRow);

    layout->addWidget(createCard(trKey("card_doc_comp", lang), docWidget));
    layout->addStretch();

    scroll->setWidget(container);
    return scroll;
}

