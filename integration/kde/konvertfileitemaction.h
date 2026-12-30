#pragma once

#include <KAbstractFileItemActionPlugin>

#include <QByteArray>
#include <QList>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVariantList>

class QAction;
class QWidget;
class KFileItemListProperties;

class KonvertFileItemAction : public KAbstractFileItemActionPlugin
{
    Q_OBJECT

public:
    KonvertFileItemAction(QObject *parent, const QVariantList &args);
    ~KonvertFileItemAction() override = default;

    QList<QAction *> actions(const KFileItemListProperties &fileItemInfos,
                             QWidget *parentWidget) override;

private:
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

    const CachedConfig &loadConfigCached();

    CachedConfig m_configCache;
};
