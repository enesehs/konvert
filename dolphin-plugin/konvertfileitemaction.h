#pragma once

#include <KAbstractFileItemActionPlugin>

#include <QDateTime>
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
        QDateTime lastModified;
        qint64 fileSize = -1;
        bool initialized = false;

        QString language;
        QSet<QString> enabledActions;
        bool dolphinFlatMenu = false;
        QStringList pinnedActions;
    };

    const CachedConfig &loadConfigCached();

    CachedConfig m_configCache;
};
