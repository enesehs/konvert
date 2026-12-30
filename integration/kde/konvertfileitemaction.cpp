#include "konvertfileitemaction.h"
#include "actions_data.h"
#include "config_reader.h"
#include "formats_data.h"

#include <KFileItem>
#include <KFileItemListProperties>
#include <KPluginFactory>

#include <QAction>
#include <QDebug>
#include <QFileInfo>
#include <QIcon>
#include <QLocale>
#include <QMenu>
#include <QMessageBox>
#include <QPointer>
#include <QProcess>
#include <QUrl>
#include <QWidget>

#include <array>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <utility>
#include <vector>

namespace {

using konvert::dolphin::ActionDef;
using konvert::dolphin::CachedConfig;
using konvert::dolphin::Category;
using konvert::dolphin::MenuGroup;
using konvert::dolphin::kAllActions;
using konvert::dolphin::kGroupOrder;
using konvert::dolphin::kMenuGroupCount;

enum class Lang : std::uint8_t {
    En = 0,
    Tr,
    De,
    Fr,
    Es,
    It,
    Ru,
    Zh,
    Ja,
};

struct LocalizedStrings {
    const char *en;
    const char *tr;
    const char *de;
    const char *fr;
    const char *es;
    const char *it;
    const char *ru;
    const char *zh;
    const char *ja;
};

constexpr LocalizedStrings kQuickConvertLabel = {
    "Convert with Options...",
    "Seçeneklerle Dönüştür...",
    "Mit Optionen konvertieren...",
    "Convertir avec options...",
    "Convertir con opciones...",
    "Converti con opzioni...",
    "Конвертировать с параметрами...",
    "使用选项转换...",
    "オプションを指定して変換...",
};

constexpr LocalizedStrings kBatchAddLabel = {
    "Add to Batch Queue",
    "Toplu İş Kuyruğuna Ekle",
    "Zur Stapelwarteschlange hinzufügen",
    "Ajouter à la file de traitement",
    "Añadir a la cola por lotes",
    "Aggiungi alla coda batch",
    "Добавить в очередь пакетов",
    "添加到批处理队列",
    "バッチキューに追加",
};

constexpr LocalizedStrings kSettingsLabel = {
    "Konvert Settings",
    "Konvert Ayarları",
    "Konvert-Einstellungen",
    "Paramètres Konvert",
    "Ajustes de Konvert",
    "Impostazioni Konvert",
    "Настройки Konvert",
    "Konvert 设置",
    "Konvert 設定",
};

constexpr LocalizedStrings kActionsSubmenuLabel = {
    "Actions",
    "İşlemler",
    "Aktionen",
    "Actions",
    "Acciones",
    "Azioni",
    "Действия",
    "操作",
    "アクション",
};

constexpr LocalizedStrings kLaunchErrorLabel = {
    "Failed to launch Konvert (%1).",
    "Konvert başlatılamadı (%1).",
    "Konvert konnte nicht gestartet werden (%1).",
    "Impossible de lancer Konvert (%1).",
    "No se pudo iniciar Konvert (%1).",
    "Impossibile avviare Konvert (%1).",
    "Не удалось запустить Konvert (%1).",
    "无法启动 Konvert (%1)。",
    "Konvert を起動できませんでした (%1)。",
};

constexpr std::array<LocalizedStrings, kMenuGroupCount> kGroupLabels = {{
    // Convert
    {
        "Convert",
        "Dönüştür",
        "Konvertieren",
        "Convertir",
        "Convertir",
        "Converti",
        "Конвертировать",
        "转换",
        "変換",
    },
    // Compress
    {
        "Compress",
        "Sıkıştır",
        "Komprimieren",
        "Compresser",
        "Comprimir",
        "Comprimi",
        "Сжать",
        "压缩",
        "圧縮",
    },
    // RotateFlip
    {
        "Rotate & Flip",
        "Döndür ve Çevir",
        "Drehen & Spiegeln",
        "Pivoter & Retourner",
        "Rotar y voltear",
        "Ruota e capovolgi",
        "Поворот и отражение",
        "旋转与翻转",
        "回転・反転",
    },
    // Transform
    {
        "Transform",
        "Düzenle",
        "Transformieren",
        "Transformer",
        "Transformar",
        "Trasforma",
        "Преобразовать",
        "变换",
        "変形",
    },
    // Extract
    {
        "Extract",
        "Ayıkla",
        "Extrahieren",
        "Extraire",
        "Extraer",
        "Estrai",
        "Извлечь",
        "提取",
        "抽出",
    },
    // Tools
    {
        "Tools",
        "Araçlar",
        "Werkzeuge",
        "Outils",
        "Herramientas",
        "Strumenti",
        "Инструменты",
        "工具",
        "ツール",
    },
}};

QString pickLocalized(const LocalizedStrings &strings, Lang lang)
{
    const char *raw = strings.en;
    switch (lang) {
    case Lang::En:
        raw = strings.en;
        break;
    case Lang::Tr:
        raw = strings.tr;
        break;
    case Lang::De:
        raw = strings.de;
        break;
    case Lang::Fr:
        raw = strings.fr;
        break;
    case Lang::Es:
        raw = strings.es;
        break;
    case Lang::It:
        raw = strings.it;
        break;
    case Lang::Ru:
        raw = strings.ru;
        break;
    case Lang::Zh:
        raw = strings.zh;
        break;
    case Lang::Ja:
        raw = strings.ja;
        break;
    }
    return QString::fromUtf8((raw != nullptr && raw[0] != '\0') ? raw : strings.en);
}

QString pickActionLabel(const ActionDef &action, Lang lang)
{
    const char *raw = action.name_en;
    switch (lang) {
    case Lang::En:
        raw = action.name_en;
        break;
    case Lang::Tr:
        raw = action.name_tr;
        break;
    case Lang::De:
        raw = action.name_de;
        break;
    case Lang::Fr:
        raw = action.name_fr;
        break;
    case Lang::Es:
        raw = action.name_es;
        break;
    case Lang::It:
        raw = action.name_it;
        break;
    case Lang::Ru:
        raw = action.name_ru;
        break;
    case Lang::Zh:
        raw = action.name_zh;
        break;
    case Lang::Ja:
        raw = action.name_ja;
        break;
    }
    return QString::fromUtf8((raw != nullptr && raw[0] != '\0') ? raw : action.name_en);
}

QString escapeMenuText(QString text)
{
    text.replace(QLatin1Char('&'), QStringLiteral("&&"));
    return text;
}

Lang resolveLanguage(const QString &configured)
{
    QString code = configured.trimmed().toLower();
    if (code.isEmpty() || code == QLatin1String("auto")) {
        code = QLocale::system().name().toLower();
    }
    for (const char sep : {'@', '.', '_', '-'}) {
        const qsizetype sepIdx = code.indexOf(QLatin1Char(sep));
        if (sepIdx >= 0) {
            code = code.left(sepIdx);
        }
    }

    if (code == QLatin1String("tr")) {
        return Lang::Tr;
    }
    if (code == QLatin1String("de")) {
        return Lang::De;
    }
    if (code == QLatin1String("fr")) {
        return Lang::Fr;
    }
    if (code == QLatin1String("es")) {
        return Lang::Es;
    }
    if (code == QLatin1String("it")) {
        return Lang::It;
    }
    if (code == QLatin1String("ru")) {
        return Lang::Ru;
    }
    if (code == QLatin1String("zh")) {
        return Lang::Zh;
    }
    if (code == QLatin1String("ja")) {
        return Lang::Ja;
    }
    return Lang::En;
}

QIcon iconWithFallback(const QString &primary, const QString &fallback)
{
    const QIcon icon = QIcon::fromTheme(primary);
    if (!icon.isNull()) {
        return icon;
    }
    return QIcon::fromTheme(fallback);
}

QIcon groupIconFor(MenuGroup group)
{
    switch (group) {
    case MenuGroup::Convert:
        return iconWithFallback(QStringLiteral("konvert-zap"), QStringLiteral("document-export"));
    case MenuGroup::Compress:
        return iconWithFallback(QStringLiteral("konvert-compress"), QStringLiteral("archive-insert"));
    case MenuGroup::RotateFlip:
        return iconWithFallback(QStringLiteral("konvert-scaling"), QStringLiteral("object-rotate-right"));
    case MenuGroup::Transform:
        return iconWithFallback(QStringLiteral("konvert-monitor"), QStringLiteral("transform-scale"));
    case MenuGroup::Extract:
        return iconWithFallback(QStringLiteral("konvert-folder"), QStringLiteral("archive-extract"));
    case MenuGroup::Tools:
        return iconWithFallback(QStringLiteral("konvert-shield"), QStringLiteral("configure"));
    }
    return iconWithFallback(QStringLiteral("konvert-symbolic"), QStringLiteral("application-x-executable"));
}

std::optional<Category> categorizeItem(const QString &mime, QString &extInOut)
{
    if (const auto fromMime = konvert::formats::categorizeMimeType(mime)) {
        if (extInOut.isEmpty()) {
            extInOut = fromMime->second;
        }
        return fromMime->first;
    }
    if (!extInOut.isEmpty()) {
        // Avoid misdetecting Qt Linguist / TypeScript .ts text files as MPEG-TS video.
        if (konvert::formats::isExcludedMimeForExtension(extInOut, mime)) {
            return std::nullopt;
        }
        return konvert::formats::categorizeExtension(extInOut);
    }
    return std::nullopt;
}

QStringList splitCmdArgs(const char *rawArgs)
{
    QStringList tokens;
    if (rawArgs == nullptr) {
        return tokens;
    }
    const QString text = QString::fromLatin1(rawArgs);
    for (const QString &part : text.split(QLatin1Char(' '), Qt::SkipEmptyParts)) {
        if (part == QLatin1String("%F") || part == QLatin1String("%f")
            || part == QLatin1String("%U") || part == QLatin1String("%u")) {
            continue;
        }
        tokens.append(part);
    }
    return tokens;
}

QAction *createLaunchAction(const QIcon &icon,
                            const QString &label,
                            QStringList cmdArgs,
                            QStringList paths,
                            KonvertFileItemAction *plugin,
                            QWidget *dialogParent,
                            QString errTemplate,
                            QObject *parent)
{
    auto *action = new QAction(icon, escapeMenuText(label), parent);
    QPointer<KonvertFileItemAction> pluginPtr(plugin);
    QPointer<QWidget> parentPtr(dialogParent);
    QObject::connect(action, &QAction::triggered, action,
                     [args = std::move(cmdArgs),
                      files = std::move(paths),
                      pluginPtr,
                      parentPtr,
                      errTpl = std::move(errTemplate)]() {
                         QStringList fullArgs = args;
                         if (!files.isEmpty()) {
                             fullArgs.append(QStringLiteral("--"));
                             fullArgs.append(files);
                         }
                         const QString binary = konvert::dolphin::resolveKonvertBinary();
                         if (!QProcess::startDetached(binary, fullArgs)) {
                             const QString errMsg = errTpl.arg(binary);
                             qWarning() << "KonvertFileItemAction:" << errMsg << "args:" << fullArgs;
                             if (pluginPtr) {
                                 Q_EMIT pluginPtr->error(errMsg);
                             } else if (parentPtr) {
                                 QMessageBox::warning(parentPtr, QStringLiteral("Konvert"), errMsg);
                             }
                         }
                     });
    return action;
}

} // namespace

KonvertFileItemAction::KonvertFileItemAction(QObject *parent, const QVariantList &args)
    : KAbstractFileItemActionPlugin(parent)
{
    Q_UNUSED(args)
}

QList<QAction *> KonvertFileItemAction::actions(const KFileItemListProperties &fileItemInfos,
                                                QWidget *parentWidget)
{
    if (parentWidget == nullptr) {
        return {};
    }

    const KFileItemList items = fileItemInfos.items();
    if (items.isEmpty()) {
        return {};
    }

    QStringList localPaths;
    localPaths.reserve(items.size());

    std::optional<Category> firstCategory;
    bool multipleCategories = false;
    QString firstExt;
    bool multipleExts = false;

    for (const KFileItem &item : items) {
        if (item.isDir()) {
            return {};
        }

        bool isLocal = false;
        QUrl localUrl = item.mostLocalUrl(&isLocal);
        if (!isLocal || !localUrl.isLocalFile()) {
            const QString fallbackLocal = item.localPath();
            if (fallbackLocal.isEmpty()) {
                return {};
            }
            localUrl = QUrl::fromLocalFile(fallbackLocal);
        }

        const QString path = localUrl.toLocalFile();
        if (path.isEmpty()) {
            return {};
        }

        const QFileInfo info(path);
        if (info.isDir()) {
            return {};
        }

        QString ext = info.suffix().toLower();
        if (ext.isEmpty()) {
            ext = item.suffix().toLower();
        }
        const QString mime = item.mimetype().trimmed().toLower();
        const std::optional<Category> cat = categorizeItem(mime, ext);
        if (!cat.has_value()) {
            return {};
        }

        if (!firstCategory.has_value()) {
            firstCategory = cat;
        } else if (*firstCategory != *cat) {
            multipleCategories = true;
        }

        if (firstExt.isEmpty()) {
            firstExt = ext;
        } else if (firstExt != ext) {
            multipleExts = true;
        }

        localPaths.append(path);
    }

    if (localPaths.isEmpty() || !firstCategory.has_value()) {
        return {};
    }

    const CachedConfig &cfg = konvert::dolphin::loadConfigCached(m_configCache);
    const Lang lang = resolveLanguage(cfg.language);
    const QString launchErrTpl = pickLocalized(kLaunchErrorLabel, lang);
    const QIcon konvertIcon = iconWithFallback(QStringLiteral("konvert-symbolic"),
                                               QStringLiteral("applications-multimedia"));
    const QIcon batchIcon = iconWithFallback(QStringLiteral("konvert-layers"),
                                             QStringLiteral("list-add"));

    // Memory safety: parent rootAction and rootMenu to parentWidget (or actionsMenu
    // when dolphin_top_level = false), and tie each QMenu lifetime to its owning
    // QAction::destroyed so closing the context menu always releases every submenu/action.
    QList<QAction *> result;
    result.reserve(1 + cfg.pinnedActions.size());
    QObject *rootOwner = parentWidget;
    QMenu *actionsMenu = nullptr;
    if (!cfg.dolphinTopLevel) {
        const QIcon actionsIcon = iconWithFallback(QStringLiteral("view-more-symbolic"),
                                                   QStringLiteral("configure"));
        auto *actionsAction = new QAction(actionsIcon,
                                          escapeMenuText(pickLocalized(kActionsSubmenuLabel, lang)),
                                          parentWidget);
        actionsMenu = new QMenu(parentWidget);
        actionsAction->setMenu(actionsMenu);
        QObject::connect(actionsAction, &QObject::destroyed, actionsMenu, &QObject::deleteLater);
        result.append(actionsAction);
        rootOwner = actionsMenu;
    }

    auto *rootAction = new QAction(konvertIcon, QStringLiteral("Konvert"), rootOwner);
    auto *rootMenu = new QMenu(parentWidget);
    rootAction->setMenu(rootMenu);
    QObject::connect(rootAction, &QObject::destroyed, rootMenu, &QObject::deleteLater);

    if (actionsMenu != nullptr) {
        actionsMenu->addAction(rootAction);
    } else {
        result.append(rootAction);
    }

    rootMenu->addAction(createLaunchAction(
        konvertIcon,
        pickLocalized(kQuickConvertLabel, lang),
        QStringList{QStringLiteral("--quick-convert")},
        localPaths,
        this,
        parentWidget,
        launchErrTpl,
        rootMenu));

    rootMenu->addAction(createLaunchAction(
        batchIcon,
        pickLocalized(kBatchAddLabel, lang),
        QStringList{QStringLiteral("--batch-add")},
        localPaths,
        this,
        parentWidget,
        launchErrTpl,
        rootMenu));

    if (!multipleCategories) {
        const Category activeCat = *firstCategory;
        const QString singleExt = multipleExts ? QString() : firstExt;
        const auto urlCount = static_cast<std::uint32_t>(localPaths.size());

        std::array<std::vector<const ActionDef *>, kMenuGroupCount> grouped;
        std::vector<const ActionDef *> eligible;
        eligible.reserve(kAllActions.size());

        for (const ActionDef &action : kAllActions) {
            if (action.category != activeCat) {
                continue;
            }
            const QString id = QString::fromLatin1(action.id);
            if (!cfg.enabledActions.contains(id)) {
                continue;
            }
            if (urlCount < action.min_urls) {
                continue;
            }
            if (konvert::formats::isRedundantTarget(action.id, singleExt)) {
                continue;
            }
            const auto groupIdx = static_cast<std::size_t>(action.group);
            if (groupIdx < kMenuGroupCount) {
                grouped[groupIdx].push_back(&action);
                eligible.push_back(&action);
            }
        }

        if (!eligible.empty()) {
            rootMenu->addSeparator();

            if (cfg.dolphinFlatMenu) {
                bool addedGroup = false;
                for (const MenuGroup group : kGroupOrder) {
                    const auto &acts = grouped[static_cast<std::size_t>(group)];
                    if (acts.empty()) {
                        continue;
                    }
                    if (addedGroup) {
                        rootMenu->addSeparator();
                    }
                    for (const ActionDef *act : acts) {
                        const QIcon actIcon = iconWithFallback(QString::fromLatin1(act->icon),
                                                               QStringLiteral("konvert-symbolic"));
                        rootMenu->addAction(createLaunchAction(
                            actIcon,
                            pickActionLabel(*act, lang),
                            splitCmdArgs(act->cmd_args),
                            localPaths,
                            this,
                            parentWidget,
                            launchErrTpl,
                            rootMenu));
                    }
                    addedGroup = true;
                }
            } else {
                for (const MenuGroup group : kGroupOrder) {
                    const auto groupIdx = static_cast<std::size_t>(group);
                    const auto &acts = grouped[groupIdx];
                    if (acts.empty()) {
                        continue;
                    }

                    const bool useSubmenu = (acts.size() >= 2)
                        || (group == MenuGroup::Convert)
                        || (group == MenuGroup::Compress)
                        || (group == MenuGroup::RotateFlip);

                    if (useSubmenu) {
                        QMenu *subMenu = rootMenu->addMenu(
                            groupIconFor(group),
                            escapeMenuText(pickLocalized(kGroupLabels[groupIdx], lang)));
                        for (const ActionDef *act : acts) {
                            const QIcon actIcon = iconWithFallback(QString::fromLatin1(act->icon),
                                                                   QStringLiteral("konvert-symbolic"));
                            subMenu->addAction(createLaunchAction(
                                actIcon,
                                pickActionLabel(*act, lang),
                                splitCmdArgs(act->cmd_args),
                                localPaths,
                                this,
                                parentWidget,
                                launchErrTpl,
                                subMenu));
                        }
                    } else {
                        const ActionDef *act = acts.front();
                        const QIcon actIcon = iconWithFallback(QString::fromLatin1(act->icon),
                                                               QStringLiteral("konvert-symbolic"));
                        rootMenu->addAction(createLaunchAction(
                            actIcon,
                            pickActionLabel(*act, lang),
                            splitCmdArgs(act->cmd_args),
                            localPaths,
                            this,
                            parentWidget,
                            launchErrTpl,
                            rootMenu));
                    }
                }
            }
        }

        // Pinned actions: exposed directly in Dolphin's top-level context menu alongside Konvert ▸
        if (!cfg.pinnedActions.isEmpty() && !eligible.empty()) {
            for (const QString &pinnedId : cfg.pinnedActions) {
                for (const ActionDef *act : eligible) {
                    if (pinnedId == QLatin1String(act->id)) {
                        const QIcon actIcon = iconWithFallback(QString::fromLatin1(act->icon),
                                                               QStringLiteral("konvert-symbolic"));
                        result.append(createLaunchAction(
                            actIcon,
                            pickActionLabel(*act, lang),
                            splitCmdArgs(act->cmd_args),
                            localPaths,
                            this,
                            parentWidget,
                            launchErrTpl,
                            parentWidget));
                        break;
                    }
                }
            }
        }
    }

    rootMenu->addSeparator();
    rootMenu->addAction(createLaunchAction(
        konvertIcon,
        pickLocalized(kSettingsLabel, lang),
        QStringList{QStringLiteral("-s")},
        QStringList{},
        this,
        parentWidget,
        launchErrTpl,
        rootMenu));

    return result;
}

K_PLUGIN_CLASS_WITH_JSON(KonvertFileItemAction, "konvertfileitemaction.json")

#include "konvertfileitemaction.moc"
