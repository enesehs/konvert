#include <QApplication>
#include <QCheckBox>
#include <QDialog>
#include <QDir>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QIcon>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QProcess>
#include <QPushButton>
#include <QStandardPaths>
#include <QStyle>
#include <QVBoxLayout>
#include <iostream>
#include "configmanager.h"
#include "mainwindow.h"
#include "quickconvertdialog.h"
#include "translator.h"

namespace {

QString formatPromptBytes(quint64 bytes) {
    constexpr double KB = 1024.0;
    constexpr double MB = KB * 1024.0;
    constexpr double GB = MB * 1024.0;
    const double b = static_cast<double>(bytes);
    if (b >= GB) return QString::number(b / GB, 'f', 1) + QStringLiteral(" GB");
    if (b >= MB) return QString::number(b / MB, 'f', 1) + QStringLiteral(" MB");
    if (b >= KB) return QString::number(b / KB, 'f', 1) + QStringLiteral(" KB");
    return QString::number(bytes) + QStringLiteral(" B");
}

int runPromptLargerOutput(quint64 origBytes, quint64 outBytes, const QString &fileName) {
    ConfigManager cfg;
    const QString lang = AppTranslator::getActiveLanguage(cfg.language);
    const QString displayFile = fileName.trimmed().isEmpty() ? QStringLiteral("file") : fileName;

    QDialog dlg;
    dlg.setWindowTitle(AppTranslator::tr(QStringLiteral("prompt_larger_title"), lang));
    dlg.setWindowIcon(QIcon(QStringLiteral(":/logo.svg")));
    dlg.setMinimumWidth(420);

    auto *rootLayout = new QVBoxLayout(&dlg);
    rootLayout->setContentsMargins(16, 16, 16, 16);
    rootLayout->setSpacing(12);

    auto *msgRow = new QHBoxLayout();
    msgRow->setSpacing(12);
    auto *iconLabel = new QLabel(&dlg);
    const QIcon warnIcon = dlg.style()->standardIcon(QStyle::SP_MessageBoxWarning);
    iconLabel->setPixmap(warnIcon.pixmap(36, 36));
    iconLabel->setAlignment(Qt::AlignTop | Qt::AlignLeft);
    msgRow->addWidget(iconLabel);

    const QString bodyText = AppTranslator::tr(QStringLiteral("prompt_larger_body"), lang)
        .arg(displayFile, formatPromptBytes(outBytes), formatPromptBytes(origBytes));
    auto *bodyLabel = new QLabel(bodyText, &dlg);
    bodyLabel->setWordWrap(true);
    bodyLabel->setObjectName(QStringLiteral("promptLargerBodyLabel"));
    msgRow->addWidget(bodyLabel, 1);
    rootLayout->addLayout(msgRow);

    auto *rememberCheck = new QCheckBox(
        AppTranslator::tr(QStringLiteral("prompt_larger_remember"), lang),
        &dlg
    );
    rememberCheck->setObjectName(QStringLiteral("promptLargerRememberCheck"));
    rememberCheck->setChecked(false);
    rootLayout->addWidget(rememberCheck);

    auto *btnRow = new QHBoxLayout();
    btnRow->addStretch();
    auto *skipBtn = new QPushButton(
        AppTranslator::tr(QStringLiteral("prompt_larger_skip"), lang),
        &dlg
    );
    skipBtn->setObjectName(QStringLiteral("promptLargerSkipBtn"));
    auto *keepBtn = new QPushButton(
        AppTranslator::tr(QStringLiteral("prompt_larger_keep"), lang),
        &dlg
    );
    keepBtn->setObjectName(QStringLiteral("promptLargerKeepBtn"));
    keepBtn->setDefault(true);
    btnRow->addWidget(skipBtn);
    btnRow->addWidget(keepBtn);
    rootLayout->addLayout(btnRow);

    QString action = QStringLiteral("keep");
    bool remember = false;
    bool buttonChosen = false;

    QObject::connect(keepBtn, &QPushButton::clicked, &dlg, [&]() {
        action = QStringLiteral("keep");
        remember = rememberCheck->isChecked();
        buttonChosen = true;
        dlg.accept();
    });
    QObject::connect(skipBtn, &QPushButton::clicked, &dlg, [&]() {
        action = QStringLiteral("skip");
        remember = rememberCheck->isChecked();
        buttonChosen = true;
        dlg.accept();
    });

    if (dlg.exec() != QDialog::Accepted || !buttonChosen) {
        action = QStringLiteral("keep");
        remember = false;
    }

    QJsonObject resultObj;
    resultObj.insert(QStringLiteral("action"), action);
    resultObj.insert(QStringLiteral("remember"), remember);
    const QByteArray jsonLine = QJsonDocument(resultObj).toJson(QJsonDocument::Compact);
    std::cout << jsonLine.constData() << '\n' << std::flush;
    return 0;
}

} // namespace

int main(int argc, char *argv[]) {
    QApplication app(argc, argv);
    app.setApplicationName("Konvert");
    app.setApplicationDisplayName("Konvert");
    app.setOrganizationName("Konvert");
    QGuiApplication::setDesktopFileName("io.github.enesehs.konvert");

    // One-shot Quick Convert / Batch Queue / Larger-Output Prompt modes bypass
    // konvert-settings.lock so they open immediately even while Settings is running.
    QStringList quickFiles;
    QStringList batchFiles;
    bool quickMode = false;
    bool batchMode = false;
    bool promptLargerMode = false;
    quint64 origBytes = 0;
    quint64 outBytes = 0;
    QString promptFile;
    for (int i = 1; i < argc; ++i) {
        const QString arg = QString::fromLocal8Bit(argv[i]);
        if (arg == "--quick-convert") {
            quickMode = true;
            for (int j = i + 1; j < argc; ++j) {
                const QString f = QString::fromLocal8Bit(argv[j]);
                if (f != "--") quickFiles.append(f);
            }
            break;
        }
        if (arg == "--batch" || arg == "--batch-open") {
            batchMode = true;
            for (int j = i + 1; j < argc; ++j) {
                const QString f = QString::fromLocal8Bit(argv[j]);
                if (f != "--") batchFiles.append(f);
            }
            break;
        }
        if (arg == "--prompt-larger-output") {
            promptLargerMode = true;
        } else if (arg == "--orig-bytes" && i + 1 < argc) {
            bool ok = false;
            const quint64 val = QString::fromLocal8Bit(argv[++i]).toULongLong(&ok);
            if (ok) origBytes = val;
        } else if (arg.startsWith(QLatin1String("--orig-bytes="))) {
            bool ok = false;
            const quint64 val = arg.mid(13).toULongLong(&ok);
            if (ok) origBytes = val;
        } else if (arg == "--out-bytes" && i + 1 < argc) {
            bool ok = false;
            const quint64 val = QString::fromLocal8Bit(argv[++i]).toULongLong(&ok);
            if (ok) outBytes = val;
        } else if (arg.startsWith(QLatin1String("--out-bytes="))) {
            bool ok = false;
            const quint64 val = arg.mid(12).toULongLong(&ok);
            if (ok) outBytes = val;
        } else if (arg == "--file" && i + 1 < argc) {
            promptFile = QString::fromLocal8Bit(argv[++i]);
        } else if (arg.startsWith(QLatin1String("--file="))) {
            promptFile = arg.mid(7);
        }
    }

    if (promptLargerMode) {
        return runPromptLargerOutput(origBytes, outBytes, promptFile);
    }

    if (quickMode) {
        QuickConvertDialog dialog(QuickConvertDialog::Mode::QuickConvert, quickFiles);
        dialog.show();
        return app.exec();
    }

    if (batchMode) {
        if (batchFiles.isEmpty()) {
            QProcess proc;
            proc.start(ConfigManager::findKonvertBinary(), {QStringLiteral("--batch-list-json")});
            if (proc.waitForFinished(2000) &&
                proc.exitStatus() == QProcess::NormalExit &&
                proc.exitCode() == 0) {
                const QJsonDocument doc = QJsonDocument::fromJson(proc.readAllStandardOutput());
                if (doc.isArray()) {
                    for (const QJsonValue &v : doc.array()) {
                        const QString p = v.toString();
                        if (!p.isEmpty()) batchFiles.append(p);
                    }
                }
            }
        }
        QuickConvertDialog dialog(QuickConvertDialog::Mode::BatchQueue, batchFiles);
        dialog.show();
        return app.exec();
    }

    // Tek örnek: ikinci açılışta mevcut pencereyi öne getir.
    QString lockDir = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
    if (lockDir.isEmpty()) {
        lockDir = QStandardPaths::writableLocation(QStandardPaths::TempLocation);
    }
    QDir().mkpath(lockDir);

    const QString lockPath = QDir(lockDir).filePath("konvert-settings.lock");
    const QString socketName = QDir(lockDir).filePath("konvert-settings.sock");

    QLockFile lock(lockPath);
    lock.setStaleLockTime(0);
    if (!lock.tryLock(100)) {
        QLocalSocket socket;
        socket.connectToServer(socketName);
        if (socket.waitForConnected(500)) {
            socket.write("ACTIVATE\n");
            socket.flush();
            socket.waitForBytesWritten(500);
            socket.disconnectFromServer();
            return 0;
        }
        if (!(lock.removeStaleLockFile() && lock.tryLock(100))) {
            return 0;
        }
    }

    MainWindow window;

#ifdef KONVERT_DEBUG
    for (int i = 1; i < argc; ++i) {
        if (QString(argv[i]) == "--screenshot-all" && i + 1 < argc) {
            window.captureScreenshots(argv[i + 1]);
            return 0;
        }
    }
#endif

    QLocalServer::removeServer(socketName);
    QLocalServer server;
    if (server.listen(socketName)) {
        QObject::connect(&server, &QLocalServer::newConnection, &window, [&server, &window]() {
            while (QLocalSocket *client = server.nextPendingConnection()) {
                client->readAll();
                client->close();
                client->deleteLater();
            }
            window.setWindowState((window.windowState() & ~Qt::WindowMinimized) | Qt::WindowActive);
            window.show();
            window.raise();
            window.activateWindow();
        });
    }

    window.show();

    return app.exec();
}
