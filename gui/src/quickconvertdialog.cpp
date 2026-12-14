#include "quickconvertdialog.h"
#include "formats_data.h"
#include "mainwindow_helpers.h"
#include "translator.h"

#include <QAbstractItemView>
#include <QCheckBox>
#include <QComboBox>
#include <QDir>
#include <QFileDialog>
#include <QFileIconProvider>
#include <QFileInfo>
#include <QFrame>
#include <QHBoxLayout>
#include <QIcon>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QListWidgetItem>
#include <QMessageBox>
#include <QProcess>
#include <QPushButton>
#include <QScrollArea>
#include <QSet>
#include <QSharedPointer>
#include <QSignalBlocker>
#include <QSpinBox>
#include <QTimer>
#include <QVBoxLayout>

QuickConvertDialog::QuickConvertDialog(Mode mode, const QStringList &files, QWidget *parent)
    : QDialog(parent)
    , m_mode(mode)
    , m_lang(AppTranslator::getActiveLanguage(m_config.language))
{
    QSet<QString> seenKeys;
    for (const QString &f : files) {
        const QString trimmed = f.trimmed();
        if (trimmed.isEmpty()) {
            continue;
        }
        const QString key = dedupKeyForPath(trimmed);
        if (!seenKeys.contains(key)) {
            seenKeys.insert(key);
            m_files.append(trimmed);
        }
    }

    setWindowTitle(
        m_mode == Mode::BatchQueue
            ? trKey("dlg_batch_queue_title", m_lang)
            : trKey("dlg_quick_convert_title", m_lang)
    );
    setWindowIcon(QIcon(":/logo.svg"));
    resize(660, 720);

    setupUi();
    refreshCategories();
}

QuickConvertDialog::~QuickConvertDialog() {
    if (m_queueProc) {
        m_queueProc->disconnect();
        if (m_queueProc->state() != QProcess::NotRunning) {
            m_queueProc->kill();
            m_queueProc->waitForFinished(500);
        }
    }
}

QuickConvertDialog::FileCategory QuickConvertDialog::categorizePath(const QString &path) {
    const QFileInfo fi(path);
    if (fi.exists() && fi.isDir()) {
        return FileCategory::Unsupported;
    }
    const QString ext = fi.suffix().toLower();
    const auto cat = konvert::formats::categorizeGuiExtension(ext);
    if (!cat.has_value()) {
        return FileCategory::Unsupported;
    }
    switch (*cat) {
        case konvert::formats::GuiCategory::Photo: return FileCategory::Photo;
        case konvert::formats::GuiCategory::Video: return FileCategory::Video;
        case konvert::formats::GuiCategory::Audio: return FileCategory::Audio;
        case konvert::formats::GuiCategory::Document: return FileCategory::Document;
        case konvert::formats::GuiCategory::Subtitle: return FileCategory::Subtitle;
    }
    return FileCategory::Unsupported;
}

QString QuickConvertDialog::dedupKeyForPath(const QString &path) {
    const QString trimmed = path.trimmed();
    if (trimmed.isEmpty()) {
        return QString();
    }
    const QFileInfo fi(trimmed);
    const QString canon = fi.canonicalFilePath();
    if (!canon.isEmpty()) {
        return canon;
    }
    const QString abs = QDir::cleanPath(fi.absoluteFilePath());
    return abs.isEmpty() ? trimmed : abs;
}

QStringList QuickConvertDialog::buildBatchAddArgs(const QStringList &paths) {
    QStringList args;
    args << QStringLiteral("--no-notify")
         << QStringLiteral("--batch-add")
         << QStringLiteral("--");
    args.append(paths);
    return args;
}

QStringList QuickConvertDialog::buildBatchRemoveArgs(const QStringList &paths) {
    QStringList args;
    args << QStringLiteral("--no-notify")
         << QStringLiteral("--batch-remove")
         << QStringLiteral("--");
    args.append(paths);
    return args;
}

QWidget* QuickConvertDialog::createCard(const QString &title, QWidget *contentWidget) {
    auto *frame = new QFrame(this);
    frame->setObjectName("konvertCard");
    frame->setFrameShape(QFrame::StyledPanel);
    frame->setStyleSheet(
        "QFrame#konvertCard { "
        "  border: 1px solid palette(midlight); "
        "  border-radius: 8px; "
        "  background-color: palette(alternate-base); "
        "  margin-top: 2px; "
        "  margin-bottom: 6px; "
        "}"
    );

    auto *layout = new QVBoxLayout(frame);
    layout->setContentsMargins(16, 14, 16, 14);

    if (!title.isEmpty()) {
        auto *lblTitle = new QLabel(QString("<b>%1</b>").arg(title.toHtmlEscaped()), frame);
        lblTitle->setStyleSheet("font-size: 1.0em; border: none; background: transparent;");
        layout->addWidget(lblTitle);

        auto *sep = new QFrame(frame);
        sep->setFrameShape(QFrame::HLine);
        sep->setStyleSheet("background-color: palette(midlight); max-height: 1px; margin-bottom: 6px; border: none;");
        layout->addWidget(sep);
    }

    layout->addWidget(contentWidget);
    return frame;
}

void QuickConvertDialog::setupUi() {
    auto *rootLayout = new QVBoxLayout(this);
    rootLayout->setContentsMargins(12, 12, 12, 12);
    rootLayout->setSpacing(10);

    auto *scroll = new QScrollArea(this);
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);

    auto *container = new QWidget(scroll);
    auto *layout = new QVBoxLayout(container);
    layout->setContentsMargins(4, 4, 4, 4);
    layout->setSpacing(10);

    // --- Summary Header Card ---
    auto *summaryWidget = new QWidget(container);
    auto *summaryLayout = new QVBoxLayout(summaryWidget);
    summaryLayout->setContentsMargins(0, 0, 0, 0);
    m_summaryLabel = new QLabel(summaryWidget);
    m_summaryLabel->setWordWrap(true);
    m_summaryLabel->setStyleSheet("font-size: 0.98em;");
    summaryLayout->addWidget(m_summaryLabel);
    layout->addWidget(createCard(trKey("qc_summary_header", m_lang), summaryWidget));

    // --- Batch Queue Card (BatchQueue mode only) ---
    if (m_mode == Mode::BatchQueue) {
        auto *queueWidget = new QWidget(container);
        auto *queueLayout = new QVBoxLayout(queueWidget);
        queueLayout->setContentsMargins(0, 0, 0, 0);
        queueLayout->setSpacing(8);

        m_queueList = new QListWidget(queueWidget);
        m_queueList->setObjectName(QStringLiteral("queueList"));
        m_queueList->setSelectionMode(QAbstractItemView::ExtendedSelection);
        m_queueList->setMinimumHeight(140);
        m_queueList->setMaximumHeight(210);
        queueLayout->addWidget(m_queueList);

        auto *queueBtnRow = new QHBoxLayout();
        m_addFilesBtn = new QPushButton(QIcon::fromTheme("list-add-symbolic"), trKey("qc_btn_add_files", m_lang), queueWidget);
        m_addFilesBtn->setObjectName(QStringLiteral("addFilesBtn"));
        connect(m_addFilesBtn, &QPushButton::clicked, this, &QuickConvertDialog::onAddFiles);
        queueBtnRow->addWidget(m_addFilesBtn);

        m_removeSelectedBtn = new QPushButton(QIcon::fromTheme("list-remove-symbolic"), trKey("qc_btn_remove_selected", m_lang), queueWidget);
        m_removeSelectedBtn->setObjectName(QStringLiteral("removeSelectedBtn"));
        connect(m_removeSelectedBtn, &QPushButton::clicked, this, &QuickConvertDialog::onRemoveSelected);
        queueBtnRow->addWidget(m_removeSelectedBtn);

        m_clearQueueBtn = new QPushButton(QIcon::fromTheme("edit-clear-all-symbolic", QIcon::fromTheme("edit-clear-symbolic")), trKey("qc_btn_clear_queue", m_lang), queueWidget);
        m_clearQueueBtn->setObjectName(QStringLiteral("clearQueueBtn"));
        connect(m_clearQueueBtn, &QPushButton::clicked, this, &QuickConvertDialog::onClearQueue);
        queueBtnRow->addWidget(m_clearQueueBtn);
        queueBtnRow->addStretch();
        queueLayout->addLayout(queueBtnRow);

        m_clearOnStartCheck = new QCheckBox(trKey("qc_chk_clear_on_start", m_lang), queueWidget);
        m_clearOnStartCheck->setChecked(true);
        queueLayout->addWidget(m_clearOnStartCheck);

        populateQueueList();
        layout->addWidget(createCard(trKey("qc_card_queue", m_lang), queueWidget));
    }

    // --- Per-Category Target Formats Card ---
    auto *targetsWidget = new QWidget(container);
    auto *targetsLayout = new QVBoxLayout(targetsWidget);
    targetsLayout->setContentsMargins(0, 0, 0, 0);
    targetsLayout->setSpacing(8);

    auto makeCategoryRow = [this, targetsWidget, targetsLayout](
        const QString &labelText,
        QWidget *&rowOut,
        QComboBox *&comboOut,
        const QList<QPair<QString, QString>> &items
    ) {
        rowOut = new QWidget(targetsWidget);
        auto *rowLayout = new QHBoxLayout(rowOut);
        rowLayout->setContentsMargins(0, 0, 0, 0);

        auto *lbl = new QLabel(QString("<b>%1:</b>").arg(labelText.toHtmlEscaped()), rowOut);
        lbl->setMinimumWidth(140);
        rowLayout->addWidget(lbl);

        comboOut = new QComboBox(rowOut);
        lbl->setBuddy(comboOut);
        comboOut->addItem(trKey("qc_opt_skip", m_lang), QString());
        for (const auto &item : items) {
            comboOut->addItem(item.first, item.second);
        }
        connect(comboOut, QOverload<int>::of(&QComboBox::currentIndexChanged), this, &QuickConvertDialog::updateConvertButtonState);
        rowLayout->addWidget(comboOut, 1);

        targetsLayout->addWidget(rowOut);
    };

    makeCategoryRow(trKey("qc_cat_photos", m_lang), m_photoRow, m_photoTargetCombo, {
        {QStringLiteral("WebP"), QStringLiteral("webp")},
        {QStringLiteral("JPG"), QStringLiteral("jpg")},
        {QStringLiteral("PNG"), QStringLiteral("png")},
        {QStringLiteral("AVIF"), QStringLiteral("avif")},
        {QStringLiteral("JXL"), QStringLiteral("jxl")},
        {trKey("qc_opt_jxl_lossless", m_lang), QStringLiteral("jxl_lossless")},
        {trKey("qc_opt_compress", m_lang), QStringLiteral("compress")},
        {trKey("qc_opt_web_opt", m_lang), QStringLiteral("web_opt")},
        {trKey("qc_opt_discord", m_lang), QStringLiteral("discord")},
        {trKey("qc_opt_strip_metadata", m_lang), QStringLiteral("strip-metadata")},
        {trKey("qc_opt_resize_1080p", m_lang), QStringLiteral("resize_1080p")},
        {trKey("qc_opt_resize_50", m_lang), QStringLiteral("resize_50")},
        {trKey("qc_opt_rotate_90", m_lang), QStringLiteral("rotate-90")},
        {trKey("qc_opt_rotate_180", m_lang), QStringLiteral("rotate-180")},
        {trKey("qc_opt_rotate_270", m_lang), QStringLiteral("rotate-270")},
        {trKey("qc_opt_flip_h", m_lang), QStringLiteral("flip-h")},
        {trKey("qc_opt_flip_v", m_lang), QStringLiteral("flip-v")},
        {trKey("qc_opt_decode_qr", m_lang), QStringLiteral("decode-qr")}
    });

    makeCategoryRow(trKey("qc_cat_videos", m_lang), m_videoRow, m_videoTargetCombo, {
        {QStringLiteral("MP4"), QStringLiteral("mp4")},
        {QStringLiteral("MKV"), QStringLiteral("mkv")},
        {QStringLiteral("WebM"), QStringLiteral("webm")},
        {QStringLiteral("AV1"), QStringLiteral("av1")},
        {QStringLiteral("3GP"), QStringLiteral("3gp")},
        {QStringLiteral("GIF"), QStringLiteral("gif")},
        {trKey("qc_opt_compress", m_lang), QStringLiteral("compress")},
        {trKey("qc_opt_discord", m_lang), QStringLiteral("discord")},
        {trKey("qc_opt_email_25mb", m_lang), QStringLiteral("email_25mb")},
        {trKey("qc_opt_extract_audio", m_lang), QStringLiteral("extract-audio")},
        {trKey("qc_opt_remove_audio", m_lang), QStringLiteral("remove-audio")},
        {trKey("qc_opt_strip_metadata", m_lang), QStringLiteral("strip-metadata")}
    });

    makeCategoryRow(trKey("qc_cat_audio", m_lang), m_audioRow, m_audioTargetCombo, {
        {QStringLiteral("MP3"), QStringLiteral("mp3")},
        {QStringLiteral("Opus"), QStringLiteral("opus")},
        {QStringLiteral("FLAC"), QStringLiteral("flac")},
        {QStringLiteral("WAV"), QStringLiteral("wav")},
        {QStringLiteral("OGG"), QStringLiteral("ogg")},
        {QStringLiteral("AAC"), QStringLiteral("aac")},
        {QStringLiteral("M4A"), QStringLiteral("m4a")},
        {trKey("qc_opt_normalize", m_lang), QStringLiteral("normalize")},
        {trKey("qc_opt_audio_to_video", m_lang), QStringLiteral("audio-to-video")},
        {trKey("qc_opt_strip_metadata", m_lang), QStringLiteral("strip-metadata")}
    });

    makeCategoryRow(trKey("qc_cat_docs", m_lang), m_docRow, m_docTargetCombo, {
        {QStringLiteral("PDF"), QStringLiteral("pdf")},
        {trKey("qc_opt_compress", m_lang), QStringLiteral("compress")},
        {QStringLiteral("PNG"), QStringLiteral("png")},
        {QStringLiteral("JPG"), QStringLiteral("jpg")},
        {QStringLiteral("TXT"), QStringLiteral("txt")},
        {QStringLiteral("HTML"), QStringLiteral("html")},
        {trKey("qc_opt_split_pdf", m_lang), QStringLiteral("split-pdf")}
    });
    if (m_photoTargetCombo) m_photoTargetCombo->setObjectName(QStringLiteral("photoTargetCombo"));
    if (m_videoTargetCombo) m_videoTargetCombo->setObjectName(QStringLiteral("videoTargetCombo"));
    if (m_audioTargetCombo) m_audioTargetCombo->setObjectName(QStringLiteral("audioTargetCombo"));
    if (m_docTargetCombo) m_docTargetCombo->setObjectName(QStringLiteral("docTargetCombo"));

    makeCategoryRow(trKey("qc_cat_subtitles", m_lang), m_subRow, m_subTargetCombo, {
        {QStringLiteral("TXT"), QStringLiteral("txt")},
        {QStringLiteral("SRT"), QStringLiteral("srt")},
        {QStringLiteral("VTT"), QStringLiteral("vtt")}
    });
    if (m_subTargetCombo) m_subTargetCombo->setObjectName(QStringLiteral("subTargetCombo"));

    m_targetsCard = createCard(trKey("qc_card_targets", m_lang), targetsWidget);
    layout->addWidget(m_targetsCard);

    // --- One-Shot Overrides Card (Never saved to config.toml) ---
    auto *ovrWidget = new QWidget(container);
    auto *ovrLayout = new QVBoxLayout(ovrWidget);
    ovrLayout->setContentsMargins(0, 0, 0, 0);
    ovrLayout->setSpacing(10);

    auto *spinRow = new QHBoxLayout();
    auto *qualLbl = new QLabel(trKey("qc_lbl_quality", m_lang), ovrWidget);
    m_qualitySpin = new QSpinBox(ovrWidget);
    qualLbl->setBuddy(m_qualitySpin);
    m_qualitySpin->setRange(1, 100);
    m_qualitySpin->setValue(qBound(1, m_config.imageQuality, 100));
    spinRow->addWidget(qualLbl);
    spinRow->addWidget(m_qualitySpin);
    spinRow->addSpacing(18);

    auto *crfLbl = new QLabel(trKey("qc_lbl_crf", m_lang), ovrWidget);
    m_crfSpin = new QSpinBox(ovrWidget);
    crfLbl->setBuddy(m_crfSpin);
    m_crfSpin->setRange(0, 51);
    m_crfSpin->setValue(qBound(0, m_config.videoCrf, 51));
    spinRow->addWidget(crfLbl);
    spinRow->addWidget(m_crfSpin);
    spinRow->addStretch();
    ovrLayout->addLayout(spinRow);

    auto *namingRow = new QHBoxLayout();
    auto *namingLbl = new QLabel(trKey("qc_lbl_naming", m_lang), ovrWidget);
    m_namingCombo = new QComboBox(ovrWidget);
    namingLbl->setBuddy(m_namingCombo);
    m_namingCombo->addItem(trKey("opt_naming_replace", m_lang), QStringLiteral("replace"));
    m_namingCombo->addItem(trKey("opt_naming_append", m_lang), QStringLiteral("append"));
    const int namingIdx = m_namingCombo->findData(m_config.namingMode);
    m_namingCombo->setCurrentIndex(namingIdx >= 0 ? namingIdx : 0);
    namingRow->addWidget(namingLbl);
    namingRow->addWidget(m_namingCombo);
    namingRow->addStretch();
    ovrLayout->addLayout(namingRow);

    m_deleteOriginalCheck = new QCheckBox(trKey("lbl_delete_original", m_lang), ovrWidget);
    m_deleteOriginalCheck->setChecked(m_config.deleteOriginal);
    ovrLayout->addWidget(m_deleteOriginalCheck);

    m_skipSameExtCheck = new QCheckBox(trKey("lbl_skip_same_ext", m_lang), ovrWidget);
    m_skipSameExtCheck->setChecked(m_config.skipSameExt);
    ovrLayout->addWidget(m_skipSameExtCheck);

    m_skipIfLargerCheck = new QCheckBox(trKey("lbl_skip_if_larger", m_lang), ovrWidget);
    m_skipIfLargerCheck->setChecked(m_config.skipIfLarger);
    ovrLayout->addWidget(m_skipIfLargerCheck);

    m_autoStripMetadataCheck = new QCheckBox(trKey("lbl_auto_strip_metadata", m_lang), ovrWidget);
    m_autoStripMetadataCheck->setObjectName(QStringLiteral("autoStripMetadataCheck"));
    m_autoStripMetadataCheck->setToolTip(trKey("tip_auto_strip_metadata", m_lang));
    m_autoStripMetadataCheck->setChecked(m_config.autoStripMetadata);
    ovrLayout->addWidget(m_autoStripMetadataCheck);

    m_forceCheck = new QCheckBox(trKey("qc_chk_force", m_lang), ovrWidget);
    m_forceCheck->setChecked(false);
    ovrLayout->addWidget(m_forceCheck);

    auto *outDirLbl = new QLabel(trKey("qc_lbl_output_dir", m_lang), ovrWidget);
    ovrLayout->addWidget(outDirLbl);

    auto *outDirRow = new QHBoxLayout();
    m_outputDirEdit = new QLineEdit(ovrWidget);
    outDirLbl->setBuddy(m_outputDirEdit);
    m_outputDirEdit->setReadOnly(true);
    m_outputDirEdit->setPlaceholderText(trKey("lbl_output_dir_default", m_lang));
    m_outputDirEdit->setText(m_config.outputDirectory);
    outDirRow->addWidget(m_outputDirEdit, 1);

    auto *browseBtn = new QPushButton(QIcon::fromTheme("document-open-symbolic"), trKey("btn_browse", m_lang), ovrWidget);
    connect(browseBtn, &QPushButton::clicked, this, [this]() {
        const QString initial = m_outputDirEdit->text().trimmed().isEmpty()
            ? QDir::homePath()
            : m_outputDirEdit->text().trimmed();
        const QString dir = QFileDialog::getExistingDirectory(this, trKey("qc_lbl_output_dir", m_lang), initial);
        if (!dir.isEmpty()) {
            m_outputDirEdit->setText(dir);
        }
    });
    outDirRow->addWidget(browseBtn);

    auto *clearDirBtn = new QPushButton(QIcon::fromTheme("edit-clear-symbolic"), trKey("btn_reset", m_lang), ovrWidget);
    connect(clearDirBtn, &QPushButton::clicked, this, [this]() {
        m_outputDirEdit->clear();
    });
    outDirRow->addWidget(clearDirBtn);
    ovrLayout->addLayout(outDirRow);

    layout->addWidget(createCard(trKey("qc_card_overrides", m_lang), ovrWidget));
    layout->addStretch();

    scroll->setWidget(container);
    rootLayout->addWidget(scroll, 1);

    // --- Bottom Action Buttons ---
    auto *actionRow = new QHBoxLayout();
    actionRow->addStretch();

    auto *cancelBtn = new QPushButton(QIcon::fromTheme("dialog-cancel"), trKey("qc_btn_cancel", m_lang), this);
    connect(cancelBtn, &QPushButton::clicked, this, &QDialog::reject);
    actionRow->addWidget(cancelBtn);

    m_convertBtn = new QPushButton(QIcon::fromTheme("system-run-symbolic"), trKey("qc_btn_convert", m_lang), this);
    m_convertBtn->setDefault(true);
    connect(m_convertBtn, &QPushButton::clicked, this, &QuickConvertDialog::onConvertNow);
    actionRow->addWidget(m_convertBtn);

    rootLayout->addLayout(actionRow);
}

void QuickConvertDialog::populateQueueList() {
    if (!m_queueList) return;
    m_queueList->clear();
    QFileIconProvider iconProvider;
    for (const QString &path : m_files) {
        auto *item = new QListWidgetItem(iconProvider.icon(QFileInfo(path)), path, m_queueList);
        item->setData(Qt::UserRole, path);
        item->setToolTip(path);
    }
}

void QuickConvertDialog::refreshCategories() {
    m_photoCount = 0;
    m_videoCount = 0;
    m_audioCount = 0;
    m_docCount = 0;
    m_subCount = 0;
    m_unsupportedCount = 0;
    bool hasPdfDoc = false;
    bool hasOfficeDoc = false;

    for (const QString &path : m_files) {
        switch (categorizePath(path)) {
            case FileCategory::Photo: ++m_photoCount; break;
            case FileCategory::Video: ++m_videoCount; break;
            case FileCategory::Audio: ++m_audioCount; break;
            case FileCategory::Document: {
                ++m_docCount;
                const QString ext = QFileInfo(path).suffix().toLower();
                if (konvert::formats::isPdfExtension(ext)) {
                    hasPdfDoc = true;
                } else if (konvert::formats::isOfficeDocExtension(ext)) {
                    hasOfficeDoc = true;
                }
                break;
            }
            case FileCategory::Subtitle: ++m_subCount; break;
            case FileCategory::Unsupported: ++m_unsupportedCount; break;
        }
    }

    updateDocumentTargetOptions(hasPdfDoc, hasOfficeDoc);

    if (m_photoRow) m_photoRow->setVisible(m_photoCount > 0);
    if (m_videoRow) m_videoRow->setVisible(m_videoCount > 0);
    if (m_audioRow) m_audioRow->setVisible(m_audioCount > 0);
    if (m_docRow) m_docRow->setVisible(m_docCount > 0);
    if (m_subRow) m_subRow->setVisible(m_subCount > 0);

    const bool anySupported = (m_photoCount + m_videoCount + m_audioCount + m_docCount + m_subCount) > 0;
    if (m_targetsCard) {
        m_targetsCard->setVisible(anySupported);
    }

    if (m_summaryLabel) {
        if (m_files.isEmpty()) {
            m_summaryLabel->setText(trKey("qc_no_files", m_lang));
        } else {
            QStringList parts;
            if (m_photoCount > 0) parts << QString("%1: <b>%2</b>").arg(trKey("qc_cat_photos", m_lang).toHtmlEscaped()).arg(m_photoCount);
            if (m_videoCount > 0) parts << QString("%1: <b>%2</b>").arg(trKey("qc_cat_videos", m_lang).toHtmlEscaped()).arg(m_videoCount);
            if (m_audioCount > 0) parts << QString("%1: <b>%2</b>").arg(trKey("qc_cat_audio", m_lang).toHtmlEscaped()).arg(m_audioCount);
            if (m_docCount > 0) parts << QString("%1: <b>%2</b>").arg(trKey("qc_cat_docs", m_lang).toHtmlEscaped()).arg(m_docCount);
            if (m_subCount > 0) parts << QString("%1: <b>%2</b>").arg(trKey("qc_cat_subtitles", m_lang).toHtmlEscaped()).arg(m_subCount);
            if (m_unsupportedCount > 0) parts << QString("%1: <b>%2</b>").arg(trKey("qc_cat_unsupported", m_lang).toHtmlEscaped()).arg(m_unsupportedCount);

            const QString totalStr = trKey("qc_total_files", m_lang).arg(m_files.size()).toHtmlEscaped();
            m_summaryLabel->setText(QString("<b>%1</b><br>%2").arg(totalStr, parts.join(" &nbsp;|&nbsp; ")));
        }
    }

    updateConvertButtonState();
}

void QuickConvertDialog::updateDocumentTargetOptions(bool hasPdfDoc, bool hasOfficeDoc) {
    if (!m_docTargetCombo) return;

    const QString prevData = m_docTargetCombo->currentData().toString();
    const QSignalBlocker blocker(m_docTargetCombo);
    m_docTargetCombo->clear();
    m_docTargetCombo->addItem(trKey("qc_opt_skip", m_lang), QString());

    if (hasOfficeDoc) {
        m_docTargetCombo->addItem(QStringLiteral("PDF"), QStringLiteral("pdf"));
    }
    if (hasPdfDoc) {
        m_docTargetCombo->addItem(trKey("qc_opt_compress", m_lang), QStringLiteral("compress"));
        m_docTargetCombo->addItem(QStringLiteral("PNG"), QStringLiteral("png"));
        m_docTargetCombo->addItem(QStringLiteral("JPG"), QStringLiteral("jpg"));
    }
    if (hasOfficeDoc) {
        m_docTargetCombo->addItem(QStringLiteral("TXT"), QStringLiteral("txt"));
        m_docTargetCombo->addItem(QStringLiteral("HTML"), QStringLiteral("html"));
    }
    if (hasPdfDoc) {
        m_docTargetCombo->addItem(trKey("qc_opt_split_pdf", m_lang), QStringLiteral("split-pdf"));
    }

    const int prevIdx = prevData.isEmpty() ? 0 : m_docTargetCombo->findData(prevData);
    m_docTargetCombo->setCurrentIndex(prevIdx >= 0 ? prevIdx : 0);
}

void QuickConvertDialog::updateConvertButtonState() {
    if (!m_convertBtn) return;
    if (m_queueOpInFlight || m_files.isEmpty()) {
        m_convertBtn->setEnabled(false);
        return;
    }

    const bool hasPhoto = m_photoCount > 0 && m_photoTargetCombo && !m_photoTargetCombo->currentData().toString().isEmpty();
    const bool hasVideo = m_videoCount > 0 && m_videoTargetCombo && !m_videoTargetCombo->currentData().toString().isEmpty();
    const bool hasAudio = m_audioCount > 0 && m_audioTargetCombo && !m_audioTargetCombo->currentData().toString().isEmpty();
    const bool hasDoc = m_docCount > 0 && m_docTargetCombo && !m_docTargetCombo->currentData().toString().isEmpty();
    const bool hasSub = m_subCount > 0 && m_subTargetCombo && !m_subTargetCombo->currentData().toString().isEmpty();

    m_convertBtn->setEnabled(hasPhoto || hasVideo || hasAudio || hasDoc || hasSub);
}

void QuickConvertDialog::setQueueBusy(bool busy) {
    m_queueOpInFlight = busy;
    if (m_addFilesBtn) m_addFilesBtn->setEnabled(!busy);
    if (m_removeSelectedBtn) m_removeSelectedBtn->setEnabled(!busy);
    if (m_clearQueueBtn) m_clearQueueBtn->setEnabled(!busy);
    if (m_queueList) m_queueList->setEnabled(!busy);
    if (m_clearOnStartCheck) m_clearOnStartCheck->setEnabled(!busy);
    updateConvertButtonState();
}

void QuickConvertDialog::runQueueCommandAsync(const QStringList &args, std::function<void(bool)> onDone) {
    if (m_queueOpInFlight) {
        return;
    }
    setQueueBusy(true);

    auto *proc = new QProcess(this);
    m_queueProc = proc;
    auto *timeoutTimer = new QTimer(proc);
    timeoutTimer->setSingleShot(true);
    auto settled = QSharedPointer<bool>::create(false);

    auto finish = [this, proc, timeoutTimer, settled, cb = std::move(onDone)](bool ok) {
        if (*settled) return;
        *settled = true;
        timeoutTimer->stop();
        if (m_queueProc == proc) {
            m_queueProc.clear();
        }
        setQueueBusy(false);
        if (proc->state() == QProcess::NotRunning) {
            proc->deleteLater();
        } else {
            connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
                    proc, &QObject::deleteLater);
        }
        if (cb) {
            cb(ok);
        }
    };

    connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
        [finish](int exitCode, QProcess::ExitStatus exitStatus) {
            finish(exitStatus == QProcess::NormalExit && exitCode == 0);
        });

    connect(proc, &QProcess::errorOccurred, this,
        [proc, finish](QProcess::ProcessError err) {
            if (err != QProcess::FailedToStart && proc->state() != QProcess::NotRunning) {
                return;
            }
            finish(false);
        });

    connect(timeoutTimer, &QTimer::timeout, this,
        [proc, finish]() {
            if (proc->state() != QProcess::NotRunning) {
                proc->kill();
            }
            finish(false);
        });

    timeoutTimer->start(5000);
    proc->start(ConfigManager::findKonvertBinary(), args);
}

void QuickConvertDialog::onAddFiles() {
    if (m_queueOpInFlight) return;
    const QStringList selected = QFileDialog::getOpenFileNames(
        this,
        trKey("qc_select_files", m_lang),
        QDir::homePath()
    );
    if (selected.isEmpty() || m_queueOpInFlight) return;

    QStringList newlyAdded;
    QSet<QString> existingKeys;
    for (const QString &existingPath : m_files) {
        const QString key = dedupKeyForPath(existingPath);
        if (!key.isEmpty()) {
            existingKeys.insert(key);
        }
    }
    for (const QString &path : selected) {
        const QString trimmed = path.trimmed();
        if (trimmed.isEmpty()) {
            continue;
        }
        const QString key = dedupKeyForPath(trimmed);
        if (!existingKeys.contains(key)) {
            existingKeys.insert(key);
            newlyAdded.append(trimmed);
        }
    }

    if (!newlyAdded.isEmpty()) {
        runQueueCommandAsync(buildBatchAddArgs(newlyAdded), [this, newlyAdded](bool ok) {
            if (!ok) {
                QMessageBox::warning(this, windowTitle(), trKey("qc_err_launch", m_lang));
                return;
            }
            QSet<QString> existing;
            for (const QString &p : m_files) {
                existing.insert(dedupKeyForPath(p));
            }
            for (const QString &p : newlyAdded) {
                const QString k = dedupKeyForPath(p);
                if (!existing.contains(k)) {
                    existing.insert(k);
                    m_files.append(p);
                }
            }
            populateQueueList();
            refreshCategories();
        });
    }
}

void QuickConvertDialog::onRemoveSelected() {
    if (m_queueOpInFlight || !m_queueList) return;
    const QList<QListWidgetItem*> selected = m_queueList->selectedItems();
    if (selected.isEmpty()) return;

    QStringList selectedPaths;
    QSet<QString> toRemove;
    for (QListWidgetItem *item : selected) {
        const QString path = item->data(Qt::UserRole).toString();
        if (!path.isEmpty() && !toRemove.contains(path)) {
            toRemove.insert(path);
            selectedPaths.append(path);
        }
    }
    if (selectedPaths.isEmpty()) return;

    runQueueCommandAsync(buildBatchRemoveArgs(selectedPaths), [this, toRemove](bool ok) {
        if (!ok) {
            QMessageBox::warning(this, windowTitle(), trKey("qc_err_launch", m_lang));
            return;
        }
        QStringList remaining;
        for (const QString &path : m_files) {
            if (!toRemove.contains(path)) {
                remaining.append(path);
            }
        }
        m_files = remaining;

        populateQueueList();
        refreshCategories();
    });
}

void QuickConvertDialog::onClearQueue() {
    if (m_queueOpInFlight) return;
    runQueueCommandAsync({QStringLiteral("--batch-clear")}, [this](bool ok) {
        if (!ok) {
            QMessageBox::warning(this, windowTitle(), trKey("qc_err_launch", m_lang));
            return;
        }
        m_files.clear();
        populateQueueList();
        refreshCategories();
    });
}

QStringList QuickConvertDialog::buildConversionArgs() const {
    QStringList args;
    if (m_files.isEmpty()) return args;

    if (m_photoCount > 0 && m_photoTargetCombo) {
        const QString val = m_photoTargetCombo->currentData().toString();
        if (!val.isEmpty()) {
            args << QStringLiteral("--target-image") << val;
        }
    }
    if (m_videoCount > 0 && m_videoTargetCombo) {
        const QString val = m_videoTargetCombo->currentData().toString();
        if (!val.isEmpty()) {
            args << QStringLiteral("--target-video") << val;
        }
    }
    if (m_audioCount > 0 && m_audioTargetCombo) {
        const QString val = m_audioTargetCombo->currentData().toString();
        if (!val.isEmpty()) {
            args << QStringLiteral("--target-audio") << val;
        }
    }
    if (m_docCount > 0 && m_docTargetCombo) {
        const QString val = m_docTargetCombo->currentData().toString();
        if (!val.isEmpty()) {
            args << QStringLiteral("--target-doc") << val;
        }
    }
    if (m_subCount > 0 && m_subTargetCombo) {
        const QString val = m_subTargetCombo->currentData().toString();
        if (!val.isEmpty()) {
            args << QStringLiteral("--target-subtitle") << val;
        }
    }

    args << QStringLiteral("--ignore-unsupported");
    args << QStringLiteral("-q") << QString::number(m_qualitySpin ? m_qualitySpin->value() : m_config.imageQuality);
    args << QStringLiteral("--crf") << QString::number(m_crfSpin ? m_crfSpin->value() : m_config.videoCrf);
    if (m_namingCombo) {
        args << QStringLiteral("--naming") << m_namingCombo->currentData().toString();
    }
    if (m_deleteOriginalCheck && m_deleteOriginalCheck->isChecked()) {
        args << QStringLiteral("--delete-original");
    } else if (m_deleteOriginalCheck) {
        args << QStringLiteral("--no-delete-original");
    }
    if (m_skipSameExtCheck && m_skipSameExtCheck->isChecked()) {
        args << QStringLiteral("--skip-same-ext");
    } else if (m_skipSameExtCheck) {
        args << QStringLiteral("--no-skip-same-ext");
    }
    if (m_skipIfLargerCheck && m_skipIfLargerCheck->isChecked()) {
        args << QStringLiteral("--skip-if-larger");
    } else if (m_skipIfLargerCheck) {
        args << QStringLiteral("--no-skip-if-larger");
    }
    if (m_autoStripMetadataCheck && m_autoStripMetadataCheck->isChecked()) {
        args << QStringLiteral("--auto-strip-metadata");
    } else if (m_autoStripMetadataCheck) {
        args << QStringLiteral("--no-auto-strip-metadata");
    }
    if (m_forceCheck && m_forceCheck->isChecked()) {
        args << QStringLiteral("-f");
    }
    if (!m_config.notificationEnabled) {
        args << QStringLiteral("--no-notify");
    }
    if (m_outputDirEdit) {
        const QString outDir = m_outputDirEdit->text().trimmed();
        if (!outDir.isEmpty()) {
            args << QStringLiteral("-o") << outDir;
        }
    }

    args << QStringLiteral("--");
    args.append(m_files);
    return args;
}

void QuickConvertDialog::onConvertNow() {
    if (m_files.isEmpty()) return;

    const QStringList args = buildConversionArgs();

    const QString konvertBin = ConfigManager::findKonvertBinary();
    if (!QProcess::startDetached(konvertBin, args)) {
        QMessageBox::warning(this, windowTitle(), trKey("qc_err_launch", m_lang));
        return;
    }

    if (m_mode == Mode::BatchQueue && m_clearOnStartCheck && m_clearOnStartCheck->isChecked()) {
        QProcess::startDetached(konvertBin, {QStringLiteral("--batch-clear")});
    }

    accept();
}
