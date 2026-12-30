#pragma once

#include "config_reader.h"

#include <KAbstractFileItemActionPlugin>

#include <QList>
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
    konvert::dolphin::CachedConfig m_configCache;
};
