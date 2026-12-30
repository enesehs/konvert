#pragma once

#include "configmanager.h"

struct ConfigManager::ConfigSnapshot {
    bool notificationEnabled = true;
    QString outputDirectory;
    QString language = QStringLiteral("auto");
    QString namingMode = QStringLiteral("replace");
    bool deleteOriginal = false;
    bool skipSameExt = false;
    bool skipIfLarger = true;
    QString discordTargetSize = QStringLiteral("10MB");
    bool autoStripMetadata = false;
    QString largerConvertPolicy = QStringLiteral("ask");
    QStringList enabledActions;
    bool dolphinTopLevel = true;
    bool dolphinFlatMenu = false;
    QStringList pinnedActions;
    int imageQuality = 85;
    bool imageLossless = false;
    int videoCrf = 23;
    QString videoPreset = QStringLiteral("medium");
    bool videoLossless = false;
    QString videoHwaccel = QStringLiteral("auto");
    QString audioBitrate = QStringLiteral("192k");
    int pdfDpi = 300;
};


namespace konvert::config_detail {

inline QString migrateActionId(const QString &item) {
    const QString trimmed = item.trimmed();
    if (trimmed == QLatin1String("discord_8mb_video") || trimmed == QLatin1String("discord_20mb_video")) {
        return QStringLiteral("discord_video");
    }
    if (trimmed == QLatin1String("discord_8mb_photo") || trimmed == QLatin1String("discord_20mb_photo")) {
        return QStringLiteral("discord_photo");
    }
    return trimmed;
}

inline QString normalizeLargerConvertPolicy(const QString &raw) {
    const QString trimmed = raw.trimmed().toLower();
    if (trimmed == QLatin1String("keep")) {
        return QStringLiteral("keep");
    }
    if (trimmed == QLatin1String("skip")) {
        return QStringLiteral("skip");
    }
    return QStringLiteral("ask");
}

} // namespace konvert::config_detail
