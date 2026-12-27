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
#include <QDBusConnection>
#include <QDBusInterface>
#include <QDBusMessage>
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
#include <QClipboard>
#include <QDialog>
#include <QDialogButtonBox>
#include <QGuiApplication>
#include <QPlainTextEdit>
#include <QSignalBlocker>
#include <QThreadPool>
#include <QMetaObject>
#include <cmath>

#ifndef KONVERT_APP_VERSION
#define KONVERT_APP_VERSION "v0.6.1"
#endif

#include "mainwindow_helpers.h"

bool MainWindow::showItemInFileManager(const QString &filePath, const QString &dbusService) {
    if (filePath.isEmpty() || !QFile::exists(filePath)) {
        return false;
    }

    QDBusInterface fm(
        dbusService,
        QStringLiteral("/org/freedesktop/FileManager1"),
        QStringLiteral("org.freedesktop.FileManager1"),
        QDBusConnection::sessionBus()
    );
    fm.setTimeout(2000);
    if (fm.isValid()) {
        const QStringList uris = { QUrl::fromLocalFile(filePath).toString() };
        const QDBusMessage reply = fm.call(QStringLiteral("ShowItems"), uris, QStringLiteral(""));
        if (reply.type() == QDBusMessage::ReplyMessage) {
            return true;
        }
    }

    const QString parentDir = QFileInfo(filePath).dir().absolutePath();
    if (!parentDir.isEmpty()) {
        QDesktopServices::openUrl(QUrl::fromLocalFile(parentDir));
    }
    return false;
}

QWidget* MainWindow::createHistoryTab() {
    const QString lang = currentLanguage();
    auto *container = new QWidget(this);
    auto *layout = new QVBoxLayout(container);
    layout->setContentsMargins(12, 12, 12, 12);
    layout->setSpacing(10);

    // Summary & Control Card
    auto *summaryWidget = new QWidget(container);
    auto *summaryLayout = new QHBoxLayout(summaryWidget);
    summaryLayout->setContentsMargins(0, 0, 0, 0);

    auto *statsLayout = new QVBoxLayout();
    m_totalOperationsLabel = new QLabel(trKey("lbl_total_operations_init", lang), summaryWidget);
    m_totalSavingsLabel = new QLabel(trKey("lbl_total_savings_init", lang), summaryWidget);
    statsLayout->addWidget(m_totalOperationsLabel);
    statsLayout->addWidget(m_totalSavingsLabel);
    summaryLayout->addLayout(statsLayout);

    summaryLayout->addStretch();

    auto *btnRefresh = new QPushButton(trKey("btn_refresh", lang), summaryWidget);
    btnRefresh->setIcon(QIcon::fromTheme("view-refresh-symbolic"));
    connect(btnRefresh, &QPushButton::clicked, this, &MainWindow::loadHistoryData);
    summaryLayout->addWidget(btnRefresh);

    auto *btnClear = new QPushButton(trKey("btn_clear_history", lang), summaryWidget);
    btnClear->setIcon(QIcon::fromTheme("edit-delete-symbolic"));
    connect(btnClear, &QPushButton::clicked, this, &MainWindow::clearHistoryData);
    summaryLayout->addWidget(btnClear);

    layout->addWidget(createCard(trKey("card_history_stats", lang), summaryWidget));

    // History Table
    m_historyTable = new QTableWidget(container);
    m_historyTable->setColumnCount(7);
    m_historyTable->setHorizontalHeaderLabels({
        trKey("hdr_date_time", lang),
        trKey("hdr_action", lang),
        trKey("hdr_files", lang),
        trKey("hdr_original", lang),
        trKey("hdr_output", lang),
        trKey("hdr_savings", lang),
        trKey("hdr_status", lang)
    });
    auto *hdr = m_historyTable->horizontalHeader();
    hdr->setStretchLastSection(false);
    hdr->setMinimumSectionSize(48);
    hdr->setSectionResizeMode(0, QHeaderView::ResizeToContents);
    hdr->setSectionResizeMode(1, QHeaderView::Stretch);
    hdr->setSectionResizeMode(2, QHeaderView::ResizeToContents);
    hdr->setSectionResizeMode(3, QHeaderView::ResizeToContents);
    hdr->setSectionResizeMode(4, QHeaderView::ResizeToContents);
    hdr->setSectionResizeMode(5, QHeaderView::ResizeToContents);
    hdr->setSectionResizeMode(6, QHeaderView::ResizeToContents);
    m_historyTable->setWordWrap(false);
    m_historyTable->setTextElideMode(Qt::ElideRight);
    m_historyTable->setAlternatingRowColors(true);
    m_historyTable->setEditTriggers(QAbstractItemView::NoEditTriggers);
    m_historyTable->setSelectionBehavior(QAbstractItemView::SelectRows);
    m_historyTable->setSelectionMode(QAbstractItemView::SingleSelection);
    m_historyTable->verticalHeader()->setVisible(false);

    layout->addWidget(m_historyTable, 1);

    // File Preview & Location Panel
    m_previewPanel = new QWidget(container);
    m_previewPanel->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Maximum);
    m_previewPanel->setMaximumHeight(112);
    auto *previewLayout = new QHBoxLayout(m_previewPanel);
    previewLayout->setContentsMargins(4, 4, 4, 4);
    previewLayout->setSpacing(12);

    m_previewThumbLabel = new QLabel(m_previewPanel);
    m_previewThumbLabel->setFixedSize(72, 72);
    m_previewThumbLabel->setAlignment(Qt::AlignCenter);
    m_previewThumbLabel->setStyleSheet("border: none; border-radius: 6px; background-color: palette(base);");
    previewLayout->addWidget(m_previewThumbLabel);

    auto *infoLayout = new QVBoxLayout();
    infoLayout->setSpacing(4);
    m_previewTitleLabel = new QLabel(trKey("lbl_preview_select", lang), m_previewPanel);
    m_previewTitleLabel->setWordWrap(false);
    m_previewTitleLabel->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    infoLayout->addWidget(m_previewTitleLabel);

    m_previewPathLabel = new QLabel("", m_previewPanel);
    m_previewPathLabel->setStyleSheet("color: palette(placeholder-text); font-size: 0.88em;");
    m_previewPathLabel->setWordWrap(false);
    m_previewPathLabel->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    infoLayout->addWidget(m_previewPathLabel);

    auto *btnRow = new QHBoxLayout();
    btnRow->setSpacing(8);

    m_previewOpenBtn = new QPushButton(trKey("btn_open_file", lang), m_previewPanel);
    m_previewOpenBtn->setIcon(QIcon::fromTheme("document-open-symbolic"));
    m_previewOpenBtn->setEnabled(false);
    connect(m_previewOpenBtn, &QPushButton::clicked, this, [this]() {
        if (!m_selectedOutputPath.isEmpty() && QFile::exists(m_selectedOutputPath)) {
            QDesktopServices::openUrl(QUrl::fromLocalFile(m_selectedOutputPath));
        }
    });
    btnRow->addWidget(m_previewOpenBtn);

    m_previewDolphinBtn = new QPushButton(trKey("btn_show_in_fm", lang), m_previewPanel);
    m_previewDolphinBtn->setIcon(QIcon::fromTheme("system-file-manager-symbolic"));
    m_previewDolphinBtn->setEnabled(false);
    connect(m_previewDolphinBtn, &QPushButton::clicked, this, [this]() {
        if (!m_selectedOutputPath.isEmpty() && QFile::exists(m_selectedOutputPath)) {
            showItemInFileManager(m_selectedOutputPath);
        }
    });
    btnRow->addWidget(m_previewDolphinBtn);
    btnRow->addStretch();
    infoLayout->addLayout(btnRow);

    previewLayout->addLayout(infoLayout, 1);

    layout->addWidget(createCard(trKey("card_history_preview", lang), m_previewPanel));

    connect(m_historyTable, &QTableWidget::itemSelectionChanged, this, &MainWindow::onHistorySelectionChanged);
    connect(m_historyTable, &QTableWidget::cellClicked, this, [this](int row, int column) {
        if (column == 6) showHistoryError(row);
    });

    return container;
}

void MainWindow::loadHistoryData() {
    if (!m_historyTable) return;
    const QString lang = currentLanguage();

    QString dataDir = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
    QString historyFile = QDir(dataDir).filePath("konvert/history.json");

    QFile file(historyFile);
    if (!file.open(QIODevice::ReadOnly)) {
        m_historyTable->setRowCount(0);
        if (m_totalOperationsLabel) m_totalOperationsLabel->setText(trKey("lbl_total_operations_init", lang));
        if (m_totalSavingsLabel) m_totalSavingsLabel->setText(trKey("lbl_total_savings_init", lang));
        onHistorySelectionChanged();
        return;
    }

    QByteArray data = file.readAll();
    file.close();

    QJsonParseError parseError;
    QJsonDocument doc = QJsonDocument::fromJson(data, &parseError);
    if (parseError.error != QJsonParseError::NoError || !doc.isArray()) {
        m_historyTable->setRowCount(0);
        if (m_totalOperationsLabel) m_totalOperationsLabel->setText(trKey("lbl_total_operations_init", lang));
        if (m_totalSavingsLabel) m_totalSavingsLabel->setText(trKey("lbl_total_savings_init", lang));
        onHistorySelectionChanged();
        return;
    }

    QJsonArray array = doc.array();
    m_historyTable->setUpdatesEnabled(false);
    m_historyTable->setRowCount(array.size());

    qint64 totalSavedBytes = 0;
    int totalFiles = 0;

    auto formatBytes = [](qint64 bytes) -> QString {
        const double KB = 1024.0;
        const double MB = KB * 1024.0;
        const double GB = MB * 1024.0;
        const QString sign = bytes < 0 ? "-" : "";
        double b = std::abs(static_cast<double>(bytes));
        if (b >= GB) return sign + QString::number(b / GB, 'f', 1) + " GB";
        if (b >= MB) return sign + QString::number(b / MB, 'f', 1) + " MB";
        if (b >= KB) return sign + QString::number(b / KB, 'f', 1) + " KB";
        return QString::number(bytes) + " B";
    };

    for (int i = 0; i < array.size(); ++i) {
        QJsonObject obj = array[i].toObject();
        QString timestamp = obj["timestamp"].toString();
        QString target = obj["target"].toString();
        int fileCount = obj["file_count"].toInt();
        qint64 origSize = static_cast<qint64>(obj["original_size_bytes"].toDouble());
        qint64 outSize = static_cast<qint64>(obj["output_size_bytes"].toDouble());
        double savingsPct = obj["savings_percent"].toDouble();
        QString status = obj["status"].toString();
        const QString normalizedStatus = status.trimmed().toLower();
        const bool isCancelled = (normalizedStatus == "cancelled"
            || normalizedStatus == "canceled"
            || normalizedStatus == "iptal"
            || normalizedStatus == "iptal edildi");
        const bool isFailed = (normalizedStatus == "failed"
            || normalizedStatus == "hata"
            || normalizedStatus == "başarısız");
        const bool isSkipped = (normalizedStatus == "skipped"
            || normalizedStatus == "atlandı");

        totalFiles += fileCount;
        // Başarısız, iptal edilen veya atlanan (Skipped) işlemler tasarruf toplamına katılmaz; büyüyen dönüşümler düşülür (imzalı delta).
        if (!isFailed && !isCancelled && !isSkipped) {
            totalSavedBytes += (origSize - outSize);
        }

        QString outPath = obj["output_path"].toString();
        auto *timeItem = new QTableWidgetItem(timestamp);
        timeItem->setData(Qt::UserRole, outPath);
        m_historyTable->setItem(i, 0, timeItem);
        const QString actionUpper = target.toUpper();
        auto *actionItem = new QTableWidgetItem(actionUpper);
        actionItem->setToolTip(actionUpper);
        m_historyTable->setItem(i, 1, actionItem);
        m_historyTable->setItem(i, 2, new QTableWidgetItem(QString::number(fileCount)));
        m_historyTable->setItem(i, 3, new QTableWidgetItem(formatBytes(origSize)));
        m_historyTable->setItem(i, 4, new QTableWidgetItem(formatBytes(outSize)));

        QString savingsStr = QString("%1%").arg(savingsPct, 0, 'f', 1);
        if (savingsPct > 0) savingsStr = QString("+%1").arg(savingsStr);
        auto *savingsItem = new QTableWidgetItem(savingsStr);
        if (savingsPct > 0) {
            savingsItem->setForeground(QColor(46, 170, 70));
        } else if (savingsPct < 0) {
            savingsItem->setForeground(QColor(218, 68, 83));
        }
        m_historyTable->setItem(i, 5, savingsItem);

        QString statusText = status;
        if (normalizedStatus == "success" || normalizedStatus == "completed") {
            statusText = trKey("status_success", lang);
        } else if (isFailed) {
            statusText = trKey("status_failed", lang);
        } else if (isCancelled) {
            statusText = trKey("status_cancelled", lang);
        } else if (normalizedStatus == "partial") {
            statusText = trKey("status_partial", lang);
        } else if (isSkipped) {
            statusText = trKey("status_skipped", lang);
        }
        auto *statusItem = new QTableWidgetItem(statusText);
        if (normalizedStatus == "success" || normalizedStatus == "completed"
            || normalizedStatus == "tamamlandı" || normalizedStatus == "başarılı") {
            statusItem->setForeground(QColor(46, 170, 70));
        } else if (normalizedStatus == "partial" || normalizedStatus == "kısmi" || isCancelled) {
            statusItem->setForeground(QColor(210, 150, 40));
        } else if (isSkipped) {
            statusItem->setForeground(QColor(127, 140, 141));
        } else {
            statusItem->setForeground(QColor(220, 80, 70));
        }
        const QString error = obj["error"].toString();
        if (!error.isEmpty()) {
            statusItem->setText(statusText + QStringLiteral("  ⓘ"));
            statusItem->setToolTip(trKey("tooltip_error_details", lang));
            statusItem->setData(Qt::UserRole, error);
        }
        m_historyTable->setItem(i, 6, statusItem);
    }
    m_historyTable->setUpdatesEnabled(true);

    if (m_totalOperationsLabel) {
        m_totalOperationsLabel->setText(trKey("lbl_total_operations_fmt", lang).arg(array.size()).arg(totalFiles));
    }
    if (m_totalSavingsLabel) {
        m_totalSavingsLabel->setText(trKey("lbl_total_savings_fmt", lang).arg(formatBytes(totalSavedBytes)));
    }

    onHistorySelectionChanged();
}

void MainWindow::onHistorySelectionChanged() {
    if (!m_historyTable) return;
    const QString lang = currentLanguage();
    int row = m_historyTable->currentRow();
    if (row < 0 || row >= m_historyTable->rowCount()) {
        m_selectedOutputPath.clear();
        if (m_previewTitleLabel) m_previewTitleLabel->setText(trKey("lbl_preview_select", lang));
        if (m_previewPathLabel) m_previewPathLabel->setText("");
        if (m_previewThumbLabel) m_previewThumbLabel->clear();
        if (m_previewOpenBtn) m_previewOpenBtn->setEnabled(false);
        if (m_previewDolphinBtn) m_previewDolphinBtn->setEnabled(false);
        return;
    }

    auto *item = m_historyTable->item(row, 0);
    if (!item) return;

    m_selectedOutputPath = item->data(Qt::UserRole).toString();

    if (m_selectedOutputPath.isEmpty() || !QFile::exists(m_selectedOutputPath)) {
        if (m_previewTitleLabel) {
            m_previewTitleLabel->setText(
                m_selectedOutputPath.isEmpty()
                    ? trKey("lbl_preview_no_path", lang)
                    : trKey("lbl_preview_missing", lang)
            );
            m_previewTitleLabel->setToolTip(QString());
        }
        if (m_previewPathLabel) {
            const int maxW = qMax(240, m_previewPathLabel->width() > 0 ? m_previewPathLabel->width() : 460);
            m_previewPathLabel->setText(QFontMetrics(m_previewPathLabel->font()).elidedText(m_selectedOutputPath, Qt::ElideMiddle, maxW));
            m_previewPathLabel->setToolTip(m_selectedOutputPath);
        }
        if (m_previewThumbLabel) m_previewThumbLabel->clear();
        if (m_previewOpenBtn) m_previewOpenBtn->setEnabled(false);
        if (m_previewDolphinBtn) m_previewDolphinBtn->setEnabled(false);
        return;
    }

    QFileInfo fi(m_selectedOutputPath);
    QString ext = fi.suffix().toLower();
    const QString sizeText = m_historyTable->item(row, 4) ? m_historyTable->item(row, 4)->text() : "";

    if (m_previewTitleLabel) {
        const int maxTitleW = qMax(220, (m_previewTitleLabel->width() > 0 ? m_previewTitleLabel->width() : 420) - 90);
        const QString elidedName = QFontMetrics(m_previewTitleLabel->font()).elidedText(fi.fileName(), Qt::ElideMiddle, maxTitleW);
        m_previewTitleLabel->setText(
            QString("<b>%1</b> (%2)").arg(elidedName.toHtmlEscaped(), sizeText.toHtmlEscaped())
        );
        m_previewTitleLabel->setToolTip(fi.fileName());
    }
    if (m_previewPathLabel) {
        const int maxW = qMax(240, m_previewPathLabel->width() > 0 ? m_previewPathLabel->width() : 460);
        m_previewPathLabel->setText(QFontMetrics(m_previewPathLabel->font()).elidedText(m_selectedOutputPath, Qt::ElideMiddle, maxW));
        m_previewPathLabel->setToolTip(m_selectedOutputPath);
    }

    const quint64 reqId = ++m_previewRequestId;
    const qreal dpr = devicePixelRatioF();

    // Küçük resmi UI iş parçacığını bloklamadan arka plan havuzunda DPR ölçekli çöz.
    if (ext == "png" || ext == "jpg" || ext == "jpeg" || ext == "webp" || ext == "avif"
        || ext == "bmp" || ext == "svg" || ext == "gif" || ext == "ico"
        || ext == "tiff" || ext == "tif")
    {
        if (m_previewThumbLabel) {
            QFileIconProvider prov;
            QPixmap placeholder = prov.icon(fi).pixmap(QSize(52, 52), dpr);
            placeholder.setDevicePixelRatio(dpr);
            m_previewThumbLabel->setPixmap(placeholder);
        }

        const QString thumbPath = m_selectedOutputPath;
        const QSize targetPx(qRound(72.0 * dpr), qRound(72.0 * dpr));
        QPointer<MainWindow> self(this);
        QThreadPool::globalInstance()->start([self, reqId, thumbPath, targetPx, dpr]() {
            QImageReader reader(thumbPath);
            reader.setAutoTransform(true);
            const QSize originalSize = reader.size();
            if (originalSize.isValid()) {
                reader.setScaledSize(originalSize.scaled(targetPx, Qt::KeepAspectRatio));
            }
            const QImage thumb = reader.read();
            if (!self) return;
            QMetaObject::invokeMethod(self, [self, reqId, thumbPath, thumb, dpr]() {
                if (!self || self->m_previewRequestId != reqId || !self->m_previewThumbLabel) {
                    return;
                }
                if (!thumb.isNull()) {
                    QPixmap pix = QPixmap::fromImage(thumb);
                    pix.setDevicePixelRatio(dpr);
                    self->m_previewThumbLabel->setPixmap(pix);
                } else {
                    QFileIconProvider prov;
                    QPixmap fallback = prov.icon(QFileInfo(thumbPath)).pixmap(QSize(52, 52), dpr);
                    fallback.setDevicePixelRatio(dpr);
                    self->m_previewThumbLabel->setPixmap(fallback);
                }
            }, Qt::QueuedConnection);
        });
    } else if (m_previewThumbLabel) {
        QFileIconProvider prov;
        QPixmap fallback = prov.icon(fi).pixmap(QSize(52, 52), dpr);
        fallback.setDevicePixelRatio(dpr);
        m_previewThumbLabel->setPixmap(fallback);
    }

    if (m_previewOpenBtn) m_previewOpenBtn->setEnabled(true);
    if (m_previewDolphinBtn) m_previewDolphinBtn->setEnabled(true);
}

void MainWindow::showHistoryError(int row) {
    const auto *statusItem = m_historyTable->item(row, 6);
    const auto *timeItem = m_historyTable->item(row, 0);
    const auto *actionItem = m_historyTable->item(row, 1);
    if (!statusItem || !timeItem || !actionItem) return;
    const QString error = statusItem->data(Qt::UserRole).toString();
    if (error.isEmpty()) return;
    const QString lang = currentLanguage();

    // The header gives a developer the context without further questions.
    const QString report = QStringLiteral("konvert %1 · %2 · %3\n\n%4")
        .arg(QStringLiteral(KONVERT_APP_VERSION), timeItem->text(), actionItem->text(), error);

    QDialog dialog(this);
    dialog.setWindowTitle(trKey("dlg_error_details_title", lang));
    dialog.resize(640, 360);
    auto *layout = new QVBoxLayout(&dialog);

    auto *text = new QPlainTextEdit(report, &dialog);
    text->setReadOnly(true);
    text->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
    layout->addWidget(text);

    auto *buttons = new QDialogButtonBox(&dialog);
    auto *btnCopy = buttons->addButton(trKey("btn_copy", lang), QDialogButtonBox::ActionRole);
    btnCopy->setIcon(QIcon::fromTheme("edit-copy-symbolic"));
    connect(btnCopy, &QPushButton::clicked, &dialog, [report]() {
        QGuiApplication::clipboard()->setText(report);
    });
    auto *btnClose = buttons->addButton(trKey("btn_close", lang), QDialogButtonBox::RejectRole);
    connect(btnClose, &QPushButton::clicked, &dialog, &QDialog::reject);
    layout->addWidget(buttons);

    dialog.exec();
}

void MainWindow::clearHistoryData() {
    const QString lang = currentLanguage();
    const auto answer = QMessageBox::question(
        this,
        trKey("dlg_clear_history_title", lang),
        trKey("dlg_clear_history_body", lang),
        QMessageBox::Yes | QMessageBox::No,
        QMessageBox::No);
    if (answer != QMessageBox::Yes) {
        return;
    }

    QString dataDir = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
    QString historyFile = QDir(dataDir).filePath("konvert/history.json");
    if (QFile::exists(historyFile) && !QFile::remove(historyFile)) {
        QMessageBox::warning(
            this,
            trKey("dlg_error_title", lang),
            trKey("dlg_clear_history_err", lang));
        return;
    }
    loadHistoryData();
    onHistorySelectionChanged();
}

