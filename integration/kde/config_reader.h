#pragma once

#include <QByteArray>
#include <QSet>
#include <QString>
#include <QStringList>

namespace konvert::dolphin {

struct CachedConfig {
    QString path;
    bool fileExists = false;
    qint64 mtimeSec = 0;
    qint64 mtimeNsec = 0;
    qint64 ctimeSec = 0;
    qint64 ctimeNsec = 0;
    quint64 dev = 0;
    quint64 ino = 0;
    qint64 fileSize = -1;
    qint64 cachedAtMs = 0;
    QByteArray contentHash;
    bool initialized = false;

    QString language;
    QSet<QString> enabledActions;
    bool dolphinTopLevel = true;
    bool dolphinFlatMenu = false;
    QStringList pinnedActions;
};

QString resolveKonvertBinary();
const CachedConfig &loadConfigCached(CachedConfig &cache);

} // namespace konvert::dolphin
