#include <QApplication>
#include <QDir>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QProcess>
#include <QStandardPaths>
#include "configmanager.h"
#include "mainwindow.h"
#include "quickconvertdialog.h"

int main(int argc, char *argv[]) {
    QApplication app(argc, argv);
    app.setApplicationName("Konvert");
    app.setApplicationDisplayName("Konvert");
    app.setOrganizationName("Konvert");
    QGuiApplication::setDesktopFileName("io.github.enesehs.konvert");

    // One-shot Quick Convert / Batch Queue modes bypass konvert-settings.lock
    // so they open immediately even while the Settings window is running.
    QStringList quickFiles;
    QStringList batchFiles;
    bool quickMode = false;
    bool batchMode = false;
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
