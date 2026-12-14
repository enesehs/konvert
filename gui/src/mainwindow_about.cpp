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

QWidget* MainWindow::createAboutTab() {
    const QString lang = currentLanguage();
    auto *scroll = new QScrollArea(this);
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);

    auto *container = new QWidget();
    auto *layout = new QVBoxLayout(container);
    layout->setContentsMargins(14, 14, 14, 14);
    layout->setSpacing(12);

    // 1. Authentic KDE Header: Logo + App Name + Subtitle
    auto *headerWidget = new QWidget(container);
    auto *headerLayout = new QVBoxLayout(headerWidget);
    headerLayout->setAlignment(Qt::AlignCenter);
    headerLayout->setContentsMargins(0, 4, 0, 4);
    headerLayout->setSpacing(6);

    auto *iconLabel = new QLabel(headerWidget);
    const qreal dpr = devicePixelRatioF();
    QPixmap logoPix = QIcon(":/logo.svg").pixmap(QSize(72, 72), dpr);
    if (!logoPix.isNull()) {
        logoPix.setDevicePixelRatio(dpr);
        iconLabel->setPixmap(logoPix);
    }
    iconLabel->setAlignment(Qt::AlignCenter);
    headerLayout->addWidget(iconLabel);

    auto *titleLabel = new QLabel(
        QString(
            "<div style='text-align: center;'>"
            "<span style='font-size: 1.55em; font-weight: bold;'>Konvert</span> "
            "<span style='font-size: 0.95em; opacity: 0.7;'>%1</span><br>"
            "<span style='font-size: 0.92em;'>%2</span></div>"
        ).arg(QString(KONVERT_APP_VERSION).toHtmlEscaped(), trKey("about_subtitle", lang).toHtmlEscaped()),
        headerWidget
    );
    titleLabel->setAlignment(Qt::AlignCenter);
    headerLayout->addWidget(titleLabel);

    layout->addWidget(createCard("", headerWidget));

    // 2. Authentic KDE About Sub-Tabs (KAboutApplicationDialog Style)
    auto *aboutTabs = new QTabWidget(container);
    aboutTabs->setDocumentMode(true);
    aboutTabs->setStyleSheet("QTabWidget::pane { border: none; }");

    // --- SUB-TAB 1: ABOUT (HAKKINDA) ---
    auto *infoWidget = new QWidget();
    auto *infoLayout = new QVBoxLayout(infoWidget);
    infoLayout->setContentsMargins(14, 14, 14, 14);
    infoLayout->setSpacing(12);

    auto *lblDesc = new QLabel(trKey("about_description", lang), infoWidget);
    lblDesc->setWordWrap(true);
    infoLayout->addWidget(lblDesc);

    auto *specGrid = new QGridLayout();
    specGrid->setVerticalSpacing(8);
    specGrid->setHorizontalSpacing(18);

    QString desktopEnv = QString::fromLocal8Bit(qgetenv("XDG_CURRENT_DESKTOP")).trimmed();
    if (desktopEnv.isEmpty()) desktopEnv = QStringLiteral("Unknown");

    auto addSpecRow = [&](int row, const QString &label, const QString &val) {
        auto *lblK = new QLabel(QString("<b>%1</b>").arg(label), infoWidget);
        auto *lblV = new QLabel(val, infoWidget);
        lblV->setOpenExternalLinks(true);
        specGrid->addWidget(lblK, row, 0);
        specGrid->addWidget(lblV, row, 1);
    };

    QString archStr = QSysInfo::buildCpuArchitecture();
    if (archStr.isEmpty()) archStr = "x86_64";

    addSpecRow(0, trKey("about_spec_version", lang), QString("%1 (%2-linux)").arg(QString(KONVERT_APP_VERSION).toHtmlEscaped(), archStr.toHtmlEscaped()));
    addSpecRow(1, trKey("about_spec_desktop", lang), desktopEnv.toHtmlEscaped());
    addSpecRow(2, trKey("about_spec_gui", lang), trKey("about_spec_gui_val", lang));
    addSpecRow(3, trKey("about_spec_engine", lang), trKey("about_spec_engine_val", lang));
    addSpecRow(4, trKey("about_spec_homepage", lang), "<a href='https://github.com/enesehs/konvert'>github.com/enesehs/konvert</a>");
    addSpecRow(5, trKey("about_spec_bugs", lang), "<a href='https://github.com/enesehs/konvert/issues'>github.com/enesehs/konvert/issues</a>");

    infoLayout->addLayout(specGrid);
    infoLayout->addStretch();
    aboutTabs->addTab(infoWidget, trKey("about_tab_info", lang));

    // --- SUB-TAB 2: AUTHORS & COMMUNITY (YAZARLAR VE TOPLULUK) ---
    auto *authorsWidget = new QWidget();
    auto *authorsLayout = new QVBoxLayout(authorsWidget);
    authorsLayout->setContentsMargins(14, 14, 14, 14);
    authorsLayout->setSpacing(12);

    auto *authorBox = new QFrame(authorsWidget);
    authorBox->setObjectName("authorBox");
    authorBox->setFrameShape(QFrame::NoFrame);
    authorBox->setStyleSheet("QFrame#authorBox { border: none; border-radius: 8px; background-color: palette(alternate-base); padding: 12px; }");
    auto *authorBoxLayout = new QVBoxLayout(authorBox);
    authorBoxLayout->setSpacing(6);
    auto *lblAuthTitle = new QLabel(QString("<b>%1</b>").arg(trKey("about_author_title", lang)), authorBox);
    auto *lblAuthDetail = new QLabel(
        QString(
            "<b>Enes Hacısağır</b> (enesehs)<br>"
            "<a href='https://enesehs.dev'>enesehs.dev</a> &bull; "
            "<a href='https://github.com/enesehs'>github.com/enesehs</a><br>"
            "<span style='font-size: 0.92em; opacity: 0.8;'>%1</span>"
        ).arg(trKey("about_author_desc", lang)),
        authorBox
    );
    lblAuthDetail->setOpenExternalLinks(true);
    authorBoxLayout->addWidget(lblAuthTitle);
    authorBoxLayout->addWidget(lblAuthDetail);
    authorsLayout->addWidget(authorBox);

    authorsLayout->addStretch();
    aboutTabs->addTab(authorsWidget, trKey("about_tab_authors", lang));

    // --- SUB-TAB 3: COMPONENTS (BİLEŞENLER) ---
    auto *compWidget = new QWidget();
    auto *compLayout = new QVBoxLayout(compWidget);
    compLayout->setContentsMargins(14, 14, 14, 14);
    compLayout->setSpacing(10);

    auto *compGrid = new QGridLayout();
    compGrid->setVerticalSpacing(8);
    compGrid->setHorizontalSpacing(16);

    auto addCompRow = [&](int row, const QString &title, const QString &desc) {
        auto *lblT = new QLabel(QString("<b>%1</b>").arg(title), compWidget);
        auto *lblD = new QLabel(desc, compWidget);
        lblD->setWordWrap(true);
        compGrid->addWidget(lblT, row, 0, Qt::AlignTop);
        compGrid->addWidget(lblD, row, 1);
    };

    addCompRow(0, "Rust & Rayon", trKey("about_comp_rust", lang));
    addCompRow(1, "Qt 6 Widgets", trKey("about_comp_qt", lang));
    addCompRow(2, "zbus & D-Bus", trKey("about_comp_zbus", lang));
    addCompRow(3, "FFmpeg", trKey("about_comp_ffmpeg", lang));
    addCompRow(4, "Potrace & Oxipng", trKey("about_comp_potrace", lang));
    addCompRow(5, "libjxl (JPEG XL)", trKey("about_comp_jxl", lang));
    addCompRow(6, "Poppler & Ghostscript", trKey("about_comp_pdf", lang));
    addCompRow(7, "ImageMagick", trKey("about_comp_im", lang));

    compLayout->addLayout(compGrid);
    compLayout->addStretch();
    aboutTabs->addTab(compWidget, trKey("about_tab_components", lang));

    // --- SUB-TAB 4: LICENSE (LİSANS) ---
    auto *licWidget = new QWidget();
    auto *licLayout = new QVBoxLayout(licWidget);
    licLayout->setContentsMargins(14, 14, 14, 14);
    licLayout->setSpacing(8);

    auto *lblLicHeader = new QLabel("<b>GNU General Public License v3.0 (GPL-3.0-or-later)</b>", licWidget);
    licLayout->addWidget(lblLicHeader);

    auto *licBrowser = new QTextBrowser(licWidget);
    licBrowser->setReadOnly(true);
    licBrowser->setOpenExternalLinks(true);
    licBrowser->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
    licBrowser->setStyleSheet("QTextBrowser { border: none; border-radius: 6px; padding: 10px; background-color: palette(alternate-base); font-size: 0.88em; }");
    licBrowser->setPlainText(
        "GNU GENERAL PUBLIC LICENSE\n"
        "Version 3, 29 June 2007\n\n"
        "Copyright (C) 2007 Free Software Foundation, Inc. <https://fsf.org/>\n\n"
        "This program is free software: you can redistribute it and/or modify\n"
        "it under the terms of the GNU General Public License as published by\n"
        "the Free Software Foundation, either version 3 of the License, or\n"
        "(at your option) any later version.\n\n"
        "This program is distributed in the hope that it will be useful,\n"
        "but WITHOUT ANY WARRANTY; without even the implied warranty of\n"
        "MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the\n"
        "GNU General Public License for more details.\n\n"
        "You should have received a copy of the GNU General Public License\n"
        "along with this program. If not, see <https://www.gnu.org/licenses/>."
    );
    licLayout->addWidget(licBrowser);
    aboutTabs->addTab(licWidget, trKey("about_tab_license", lang));

    layout->addWidget(aboutTabs);
    layout->addStretch();

    scroll->setWidget(container);
    return scroll;
}

