#include "konvertfileitemaction.h"
#include "actions_data.h"

#include <KFileItem>
#include <KFileItemListProperties>
#include <KPluginFactory>

#include <QAction>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIcon>
#include <QLocale>
#include <QMenu>
#include <QMessageBox>
#include <QPointer>
#include <QProcess>
#include <QStandardPaths>
#include <QStringView>
#include <QUrl>
#include <QWidget>

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <optional>
#include <string_view>
#include <vector>

#ifdef Q_OS_UNIX
#include <sys/stat.h>
#endif

namespace {

using konvert::dolphin::ActionDef;
using konvert::dolphin::Category;
using konvert::dolphin::MenuGroup;
using konvert::dolphin::kAllActions;
using konvert::dolphin::kGroupOrder;
using konvert::dolphin::kMenuGroupCount;

constexpr qint64 kMaxConfigBytes = 1024 * 1024; // 1 MiB safety cap

enum class Lang : std::uint8_t {
    En = 0,
    Tr,
    De,
    Fr,
    Es,
    Ru,
};

struct LocalizedStrings {
    const char *en;
    const char *tr;
    const char *de;
    const char *fr;
    const char *es;
    const char *ru;
};

constexpr LocalizedStrings kQuickConvertLabel = {
    "Convert with Options...",
    "Seçeneklerle Dönüştür...",
    "Mit Optionen konvertieren...",
    "Convertir avec options...",
    "Convertir con opciones...",
    "Конвертировать с параметрами...",
};

constexpr LocalizedStrings kBatchAddLabel = {
    "Add to Batch Queue",
    "Toplu İş Kuyruğuna Ekle",
    "Zur Stapelwarteschlange hinzufügen",
    "Ajouter à la file de traitement",
    "Añadir a la cola por lotes",
    "Добавить в очередь пакетов",
};

constexpr LocalizedStrings kSettingsLabel = {
    "Konvert Settings",
    "Konvert Ayarları",
    "Konvert-Einstellungen",
    "Paramètres Konvert",
    "Ajustes de Konvert",
    "Настройки Konvert",
};

constexpr LocalizedStrings kActionsSubmenuLabel = {
    "Actions",
    "İşlemler",
    "Aktionen",
    "Actions",
    "Acciones",
    "Действия",
};

constexpr LocalizedStrings kLaunchErrorLabel = {
    "Failed to launch Konvert (%1).",
    "Konvert başlatılamadı (%1).",
    "Konvert konnte nicht gestartet werden (%1).",
    "Impossible de lancer Konvert (%1).",
    "No se pudo iniciar Konvert (%1).",
    "Не удалось запустить Konvert (%1).",
};

constexpr std::array<LocalizedStrings, kMenuGroupCount> kGroupLabels = {{
    // Convert
    {
        "Convert",
        "Dönüştür",
        "Konvertieren",
        "Convertir",
        "Convertir",
        "Конвертировать",
    },
    // Compress
    {
        "Compress",
        "Sıkıştır",
        "Komprimieren",
        "Compresser",
        "Comprimir",
        "Сжать",
    },
    // RotateFlip
    {
        "Rotate & Flip",
        "Döndür ve Çevir",
        "Drehen & Spiegeln",
        "Pivoter & Retourner",
        "Rotar y voltear",
        "Поворот и отражение",
    },
    // Transform
    {
        "Transform",
        "Düzenle",
        "Transformieren",
        "Transformer",
        "Transformar",
        "Преобразовать",
    },
    // Extract
    {
        "Extract",
        "Ayıkla",
        "Extrahieren",
        "Extraire",
        "Extraer",
        "Извлечь",
    },
    // Tools
    {
        "Tools",
        "Araçlar",
        "Werkzeuge",
        "Outils",
        "Herramientas",
        "Инструменты",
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
    case Lang::Ru:
        raw = strings.ru;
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
    case Lang::Ru:
        raw = action.name_ru;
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
    const qsizetype sepIdx = code.indexOf(QLatin1Char('_'));
    if (sepIdx > 0) {
        code = code.left(sepIdx);
    }
    const qsizetype dashIdx = code.indexOf(QLatin1Char('-'));
    if (dashIdx > 0) {
        code = code.left(dashIdx);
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
    if (code == QLatin1String("ru")) {
        return Lang::Ru;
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

QSet<QString> defaultEnabledActions()
{
    QSet<QString> result;
    result.reserve(static_cast<qsizetype>(kAllActions.size()));
    for (const ActionDef &action : kAllActions) {
        if (action.default_enabled) {
            result.insert(QString::fromLatin1(action.id));
        }
    }
    return result;
}

QString resolveConfigPath()
{
    const QString xdg = qEnvironmentVariable("XDG_CONFIG_HOME").trimmed();
    if (!xdg.isEmpty()) {
        const QDir xdgDir(xdg);
        if (xdgDir.isAbsolute()) {
            return xdgDir.filePath(QStringLiteral("konvert/config.toml"));
        }
    }
    return QDir::homePath() + QStringLiteral("/.config/konvert/config.toml");
}

QString resolveKonvertBinary()
{
    const QStringList candidates = {
        QDir::homePath() + QStringLiteral("/.local/bin/konvert"),
        QStringLiteral("/usr/bin/konvert"),
        QStringLiteral("/usr/local/bin/konvert"),
    };
    for (const QString &candidate : candidates) {
        const QFileInfo fi(candidate);
        if (fi.exists() && fi.isFile() && fi.isExecutable()) {
            const QString canonical = fi.canonicalFilePath();
            return canonical.isEmpty() ? fi.absoluteFilePath() : canonical;
        }
    }
    const QString inPath = QStandardPaths::findExecutable(QStringLiteral("konvert"));
    return inPath.isEmpty() ? QStringLiteral("konvert") : inPath;
}

QString normalizeActionId(QString id)
{
    id = id.trimmed();
    if (id == QLatin1String("discord_8mb_video")) {
        return QStringLiteral("discord_20mb_video");
    }
    if (id == QLatin1String("discord_8mb_photo")) {
        return QStringLiteral("discord_20mb_photo");
    }
    return id;
}

QString stripTomlComment(const QString &raw)
{
    bool inDouble = false;
    bool inSingle = false;
    bool escaped = false;

    for (qsizetype i = 0; i < raw.size(); ++i) {
        const QChar ch = raw.at(i);
        if (escaped) {
            escaped = false;
            continue;
        }
        if (inDouble && ch == QLatin1Char('\\')) {
            escaped = true;
            continue;
        }
        if (!inSingle && ch == QLatin1Char('"')) {
            inDouble = !inDouble;
        } else if (!inDouble && ch == QLatin1Char('\'')) {
            inSingle = !inSingle;
        } else if (!inDouble && !inSingle && ch == QLatin1Char('#')) {
            return raw.left(i).trimmed();
        }
    }
    return raw.trimmed();
}

QString unquoteTomlString(QString val)
{
    val = val.trimmed();
    if (val.size() >= 2 && val.startsWith(QLatin1Char('"')) && val.endsWith(QLatin1Char('"'))) {
        const QString inner = val.mid(1, val.size() - 2);
        QString out;
        out.reserve(inner.size());
        for (qsizetype i = 0; i < inner.size(); ++i) {
            const QChar ch = inner.at(i);
            if (ch == QLatin1Char('\\') && i + 1 < inner.size()) {
                const QChar nxt = inner.at(i + 1);
                if (nxt == QLatin1Char('"') || nxt == QLatin1Char('\\')) {
                    out.append(nxt);
                } else if (nxt == QLatin1Char('n')) {
                    out.append(QLatin1Char('\n'));
                } else if (nxt == QLatin1Char('r')) {
                    out.append(QLatin1Char('\r'));
                } else if (nxt == QLatin1Char('t')) {
                    out.append(QLatin1Char('\t'));
                } else {
                    out.append(nxt);
                }
                ++i;
            } else {
                out.append(ch);
            }
        }
        return out;
    }
    if (val.size() >= 2 && val.startsWith(QLatin1Char('\'')) && val.endsWith(QLatin1Char('\''))) {
        return val.mid(1, val.size() - 2);
    }
    return val;
}

// Parse quoted string items from a TOML array fragment until ']' (if present).
// Returns true if the closing ']' was encountered outside quotes.
bool parseTomlArrayChunk(QStringView chunk, QStringList &target)
{
    qsizetype i = 0;
    const qsizetype n = chunk.size();

    while (i < n) {
        const QChar ch = chunk.at(i);
        if (ch == QLatin1Char(']')) {
            return true;
        }
        if (ch == QLatin1Char('"')) {
            ++i;
            QString item;
            while (i < n) {
                const QChar c = chunk.at(i);
                if (c == QLatin1Char('\\') && i + 1 < n) {
                    const QChar nxt = chunk.at(i + 1);
                    if (nxt == QLatin1Char('"') || nxt == QLatin1Char('\\')) {
                        item.append(nxt);
                    } else {
                        item.append(nxt);
                    }
                    i += 2;
                    continue;
                }
                ++i;
                if (c == QLatin1Char('"')) {
                    break;
                }
                item.append(c);
            }
            const QString norm = normalizeActionId(item);
            if (!norm.isEmpty()) {
                target.append(norm);
            }
            continue;
        }
        if (ch == QLatin1Char('\'')) {
            ++i;
            const qsizetype start = i;
            while (i < n && chunk.at(i) != QLatin1Char('\'')) {
                ++i;
            }
            const QString norm = normalizeActionId(chunk.mid(start, i - start).toString());
            if (!norm.isEmpty()) {
                target.append(norm);
            }
            if (i < n && chunk.at(i) == QLatin1Char('\'')) {
                ++i;
            }
            continue;
        }
        ++i;
    }
    return false;
}

std::optional<Category> categorizeExtension(const QString &ext)
{
    if (ext.isEmpty()) {
        return std::nullopt;
    }

    // Matches supported extensions in src/converter/ (excludes unsupported .doc, .ssa, .ass)
    static constexpr std::array<std::pair<QLatin1StringView, Category>, 40> kExtMap = {{
        // photos
        {QLatin1StringView("png"), Category::Photos},
        {QLatin1StringView("jpg"), Category::Photos},
        {QLatin1StringView("jpeg"), Category::Photos},
        {QLatin1StringView("webp"), Category::Photos},
        {QLatin1StringView("avif"), Category::Photos},
        {QLatin1StringView("jxl"), Category::Photos},
        {QLatin1StringView("bmp"), Category::Photos},
        {QLatin1StringView("ico"), Category::Photos},
        {QLatin1StringView("tiff"), Category::Photos},
        {QLatin1StringView("tif"), Category::Photos},
        {QLatin1StringView("qoi"), Category::Photos},
        {QLatin1StringView("svg"), Category::Photos},
        {QLatin1StringView("heic"), Category::Photos},
        {QLatin1StringView("heif"), Category::Photos},
        {QLatin1StringView("gif"), Category::Photos},
        // videos
        {QLatin1StringView("mp4"), Category::Videos},
        {QLatin1StringView("mkv"), Category::Videos},
        {QLatin1StringView("webm"), Category::Videos},
        {QLatin1StringView("avi"), Category::Videos},
        {QLatin1StringView("mov"), Category::Videos},
        {QLatin1StringView("flv"), Category::Videos},
        {QLatin1StringView("wmv"), Category::Videos},
        {QLatin1StringView("m4v"), Category::Videos},
        {QLatin1StringView("ts"), Category::Videos},
        {QLatin1StringView("3gp"), Category::Videos},
        {QLatin1StringView("3g2"), Category::Videos},
        // music
        {QLatin1StringView("mp3"), Category::Music},
        {QLatin1StringView("wav"), Category::Music},
        {QLatin1StringView("flac"), Category::Music},
        {QLatin1StringView("ogg"), Category::Music},
        {QLatin1StringView("m4a"), Category::Music},
        {QLatin1StringView("aac"), Category::Music},
        {QLatin1StringView("opus"), Category::Music},
        {QLatin1StringView("wma"), Category::Music},
        {QLatin1StringView("aiff"), Category::Music},
        // pdf
        {QLatin1StringView("pdf"), Category::Pdf},
        // udf
        {QLatin1StringView("udf"), Category::Udf},
        // word
        {QLatin1StringView("docx"), Category::Word},
        // subtitles
        {QLatin1StringView("srt"), Category::Subtitles},
        {QLatin1StringView("vtt"), Category::Subtitles},
    }};

    for (const auto &[mappedExt, cat] : kExtMap) {
        if (ext == mappedExt) {
            return cat;
        }
    }
    return std::nullopt;
}

struct MimeMapping {
    QLatin1StringView mime;
    Category category;
    QLatin1StringView canonicalExt;
};

static constexpr std::array<MimeMapping, 45> kMimeMap = {{
    // photos
    {QLatin1StringView("image/png"), Category::Photos, QLatin1StringView("png")},
    {QLatin1StringView("image/jpeg"), Category::Photos, QLatin1StringView("jpg")},
    {QLatin1StringView("image/webp"), Category::Photos, QLatin1StringView("webp")},
    {QLatin1StringView("image/avif"), Category::Photos, QLatin1StringView("avif")},
    {QLatin1StringView("image/jxl"), Category::Photos, QLatin1StringView("jxl")},
    {QLatin1StringView("image/bmp"), Category::Photos, QLatin1StringView("bmp")},
    {QLatin1StringView("image/x-ms-bmp"), Category::Photos, QLatin1StringView("bmp")},
    {QLatin1StringView("image/x-icon"), Category::Photos, QLatin1StringView("ico")},
    {QLatin1StringView("image/vnd.microsoft.icon"), Category::Photos, QLatin1StringView("ico")},
    {QLatin1StringView("image/tiff"), Category::Photos, QLatin1StringView("tiff")},
    {QLatin1StringView("image/qoi"), Category::Photos, QLatin1StringView("qoi")},
    {QLatin1StringView("image/x-qoi"), Category::Photos, QLatin1StringView("qoi")},
    {QLatin1StringView("image/svg+xml"), Category::Photos, QLatin1StringView("svg")},
    {QLatin1StringView("image/heic"), Category::Photos, QLatin1StringView("heic")},
    {QLatin1StringView("image/heif"), Category::Photos, QLatin1StringView("heif")},
    {QLatin1StringView("image/gif"), Category::Photos, QLatin1StringView("gif")},
    // videos
    {QLatin1StringView("video/mp4"), Category::Videos, QLatin1StringView("mp4")},
    {QLatin1StringView("video/x-matroska"), Category::Videos, QLatin1StringView("mkv")},
    {QLatin1StringView("video/webm"), Category::Videos, QLatin1StringView("webm")},
    {QLatin1StringView("video/avi"), Category::Videos, QLatin1StringView("avi")},
    {QLatin1StringView("video/x-msvideo"), Category::Videos, QLatin1StringView("avi")},
    {QLatin1StringView("video/msvideo"), Category::Videos, QLatin1StringView("avi")},
    {QLatin1StringView("video/quicktime"), Category::Videos, QLatin1StringView("mov")},
    {QLatin1StringView("video/x-flv"), Category::Videos, QLatin1StringView("flv")},
    {QLatin1StringView("video/x-ms-wmv"), Category::Videos, QLatin1StringView("wmv")},
    {QLatin1StringView("video/x-m4v"), Category::Videos, QLatin1StringView("m4v")},
    {QLatin1StringView("video/mp2t"), Category::Videos, QLatin1StringView("ts")},
    {QLatin1StringView("video/3gpp"), Category::Videos, QLatin1StringView("3gp")},
    {QLatin1StringView("video/3gpp2"), Category::Videos, QLatin1StringView("3g2")},
    // music
    {QLatin1StringView("audio/mpeg"), Category::Music, QLatin1StringView("mp3")},
    {QLatin1StringView("audio/mp3"), Category::Music, QLatin1StringView("mp3")},
    {QLatin1StringView("audio/wav"), Category::Music, QLatin1StringView("wav")},
    {QLatin1StringView("audio/x-wav"), Category::Music, QLatin1StringView("wav")},
    {QLatin1StringView("audio/vnd.wave"), Category::Music, QLatin1StringView("wav")},
    {QLatin1StringView("audio/flac"), Category::Music, QLatin1StringView("flac")},
    {QLatin1StringView("audio/x-flac"), Category::Music, QLatin1StringView("flac")},
    {QLatin1StringView("audio/ogg"), Category::Music, QLatin1StringView("ogg")},
    {QLatin1StringView("audio/x-vorbis+ogg"), Category::Music, QLatin1StringView("ogg")},
    {QLatin1StringView("audio/mp4"), Category::Music, QLatin1StringView("m4a")},
    {QLatin1StringView("audio/x-m4a"), Category::Music, QLatin1StringView("m4a")},
    {QLatin1StringView("audio/aac"), Category::Music, QLatin1StringView("aac")},
    {QLatin1StringView("audio/x-aac"), Category::Music, QLatin1StringView("aac")},
    {QLatin1StringView("audio/opus"), Category::Music, QLatin1StringView("opus")},
    {QLatin1StringView("audio/x-opus+ogg"), Category::Music, QLatin1StringView("opus")},
    {QLatin1StringView("audio/x-ms-wma"), Category::Music, QLatin1StringView("wma")},
}};

// Note: audio/x-aiff, application/pdf, application/x-udf, docx, srt, vtt checked below
std::optional<std::pair<Category, QString>> categorizeMimeType(const QString &mime)
{
    if (mime.isEmpty()) {
        return std::nullopt;
    }
    for (const MimeMapping &entry : kMimeMap) {
        if (mime == entry.mime) {
            return std::make_pair(entry.category, QString(entry.canonicalExt));
        }
    }
    if (mime == QLatin1String("audio/x-aiff")) {
        return std::make_pair(Category::Music, QStringLiteral("aiff"));
    }
    if (mime == QLatin1String("application/pdf")) {
        return std::make_pair(Category::Pdf, QStringLiteral("pdf"));
    }
    if (mime == QLatin1String("application/x-udf")) {
        return std::make_pair(Category::Udf, QStringLiteral("udf"));
    }
    if (mime == QLatin1String("application/vnd.openxmlformats-officedocument.wordprocessingml.document")) {
        return std::make_pair(Category::Word, QStringLiteral("docx"));
    }
    if (mime == QLatin1String("application/x-subrip")) {
        return std::make_pair(Category::Subtitles, QStringLiteral("srt"));
    }
    if (mime == QLatin1String("text/vtt")) {
        return std::make_pair(Category::Subtitles, QStringLiteral("vtt"));
    }
    return std::nullopt;
}

std::optional<Category> categorizeItem(const QString &mime, QString &extInOut)
{
    if (const auto fromMime = categorizeMimeType(mime)) {
        if (extInOut.isEmpty()) {
            extInOut = fromMime->second;
        }
        return fromMime->first;
    }
    if (!extInOut.isEmpty()) {
        // Avoid misdetecting Qt Linguist / TypeScript .ts text files as MPEG-TS video.
        if (extInOut == QLatin1String("ts")
            && (mime.startsWith(QLatin1String("text/")) || mime.contains(QLatin1String("linguist")))) {
            return std::nullopt;
        }
        return categorizeExtension(extInOut);
    }
    return std::nullopt;
}

bool isRedundantTarget(std::string_view actionId, const QString &singleExt)
{
    if (singleExt.isEmpty()) {
        return false;
    }

    // Matches REDUNDANT_TARGET_EXTS in src/desktop/nautilus.rs
    struct RedundantEntry {
        std::string_view actionId;
        QLatin1StringView ext1;
        QLatin1StringView ext2;
    };

    static constexpr std::array<RedundantEntry, 23> kRedundant = {{
        {"to_webp", QLatin1StringView("webp"), QLatin1StringView("")},
        {"to_jpg", QLatin1StringView("jpg"), QLatin1StringView("jpeg")},
        {"to_png", QLatin1StringView("png"), QLatin1StringView("")},
        {"to_avif", QLatin1StringView("avif"), QLatin1StringView("")},
        {"to_jxl", QLatin1StringView("jxl"), QLatin1StringView("")},
        {"to_svg", QLatin1StringView("svg"), QLatin1StringView("")},
        {"to_ico", QLatin1StringView("ico"), QLatin1StringView("")},
        {"to_heic", QLatin1StringView("heic"), QLatin1StringView("heif")},
        {"to_bmp", QLatin1StringView("bmp"), QLatin1StringView("")},
        {"to_mp4", QLatin1StringView("mp4"), QLatin1StringView("")},
        {"to_webm", QLatin1StringView("webm"), QLatin1StringView("")},
        {"to_mkv", QLatin1StringView("mkv"), QLatin1StringView("")},
        {"to_gif", QLatin1StringView("gif"), QLatin1StringView("")},
        {"to_3gp", QLatin1StringView("3gp"), QLatin1StringView("3g2")},
        {"to_mp3", QLatin1StringView("mp3"), QLatin1StringView("")},
        {"to_opus", QLatin1StringView("opus"), QLatin1StringView("")},
        {"to_flac", QLatin1StringView("flac"), QLatin1StringView("")},
        {"to_wav", QLatin1StringView("wav"), QLatin1StringView("")},
        {"to_ogg", QLatin1StringView("ogg"), QLatin1StringView("")},
        {"to_aac", QLatin1StringView("aac"), QLatin1StringView("")},
        {"to_m4a", QLatin1StringView("m4a"), QLatin1StringView("")},
        {"sub_to_srt", QLatin1StringView("srt"), QLatin1StringView("")},
        {"sub_to_vtt", QLatin1StringView("vtt"), QLatin1StringView("")},
    }};

    for (const RedundantEntry &entry : kRedundant) {
        if (entry.actionId == actionId) {
            if (singleExt == entry.ext1) {
                return true;
            }
            if (!entry.ext2.isEmpty() && singleExt == entry.ext2) {
                return true;
            }
            return false;
        }
    }
    return false;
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
                         const QString binary = resolveKonvertBinary();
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

struct ConfigFileStat {
    bool exists = false;
    quint64 dev = 0;
    quint64 ino = 0;
    qint64 fileSize = -1;
    qint64 mtimeSec = 0;
    qint64 mtimeNsec = 0;
    qint64 ctimeSec = 0;
    qint64 ctimeNsec = 0;
    qint64 mtimeMs = -1;
};

ConfigFileStat statConfigFile(const QString &cfgPath)
{
    ConfigFileStat out;
#ifdef Q_OS_UNIX
    struct stat st {};
    const QByteArray encoded = QFile::encodeName(cfgPath);
    if (::stat(encoded.constData(), &st) == 0 && S_ISREG(st.st_mode)) {
        out.exists = true;
        out.dev = static_cast<quint64>(st.st_dev);
        out.ino = static_cast<quint64>(st.st_ino);
        out.fileSize = static_cast<qint64>(st.st_size);
        out.mtimeSec = static_cast<qint64>(st.st_mtim.tv_sec);
        out.mtimeNsec = static_cast<qint64>(st.st_mtim.tv_nsec);
        out.ctimeSec = static_cast<qint64>(st.st_ctim.tv_sec);
        out.ctimeNsec = static_cast<qint64>(st.st_ctim.tv_nsec);
        out.mtimeMs = (out.mtimeSec * 1000) + (out.mtimeNsec / 1000000);
    }
#else
    const QFileInfo fi(cfgPath);
    if (fi.exists() && fi.isFile()) {
        out.exists = true;
        out.fileSize = fi.size();
        const QDateTime dt = fi.lastModified();
        out.mtimeMs = dt.isValid() ? dt.toMSecsSinceEpoch() : -1;
        out.mtimeSec = out.mtimeMs >= 0 ? (out.mtimeMs / 1000) : 0;
        out.mtimeNsec = out.mtimeMs >= 0 ? ((out.mtimeMs % 1000) * 1000000) : 0;
    }
#endif
    return out;
}

} // namespace

KonvertFileItemAction::KonvertFileItemAction(QObject *parent, const QVariantList &args)
    : KAbstractFileItemActionPlugin(parent)
{
    Q_UNUSED(args)
}

const KonvertFileItemAction::CachedConfig &KonvertFileItemAction::loadConfigCached()
{
    const QString cfgPath = resolveConfigPath();
    const ConfigFileStat stInfo = statConfigFile(cfgPath);
    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();

    if (!stInfo.exists) {
        if (m_configCache.initialized
            && m_configCache.path == cfgPath
            && !m_configCache.fileExists) {
            return m_configCache;
        }
        CachedConfig emptyCfg;
        emptyCfg.path = cfgPath;
        emptyCfg.fileExists = false;
        emptyCfg.cachedAtMs = nowMs;
        emptyCfg.initialized = true;
        emptyCfg.enabledActions = defaultEnabledActions();
        emptyCfg.dolphinTopLevel = true;
        emptyCfg.dolphinFlatMenu = false;
        m_configCache = std::move(emptyCfg);
        return m_configCache;
    }

    const bool withinSafetyWindow =
        (stInfo.mtimeMs >= 0 && std::abs(nowMs - stInfo.mtimeMs) <= 1500)
        || (m_configCache.initialized && std::abs(nowMs - m_configCache.cachedAtMs) <= 1500
            && stInfo.mtimeNsec == 0);

    if (m_configCache.initialized
        && m_configCache.path == cfgPath
        && m_configCache.fileExists
        && !withinSafetyWindow
        && m_configCache.dev == stInfo.dev
        && m_configCache.ino == stInfo.ino
        && m_configCache.fileSize == stInfo.fileSize
        && m_configCache.mtimeSec == stInfo.mtimeSec
        && m_configCache.mtimeNsec == stInfo.mtimeNsec
        && m_configCache.ctimeSec == stInfo.ctimeSec
        && m_configCache.ctimeNsec == stInfo.ctimeNsec) {
        return m_configCache;
    }

    QFile file(cfgPath);
    if (!file.open(QIODevice::ReadOnly)) {
        CachedConfig fallback;
        fallback.path = cfgPath;
        fallback.fileExists = false;
        fallback.initialized = false;
        fallback.enabledActions = defaultEnabledActions();
        fallback.dolphinTopLevel = true;
        fallback.dolphinFlatMenu = false;
        m_configCache = std::move(fallback);
        return m_configCache;
    }

    const QByteArray rawBytes = file.read(kMaxConfigBytes);
    const QByteArray hash = QCryptographicHash::hash(rawBytes, QCryptographicHash::Sha256);

    if (m_configCache.initialized
        && m_configCache.path == cfgPath
        && m_configCache.fileExists
        && m_configCache.contentHash == hash) {
        m_configCache.dev = stInfo.dev;
        m_configCache.ino = stInfo.ino;
        m_configCache.fileSize = stInfo.fileSize;
        m_configCache.mtimeSec = stInfo.mtimeSec;
        m_configCache.mtimeNsec = stInfo.mtimeNsec;
        m_configCache.ctimeSec = stInfo.ctimeSec;
        m_configCache.ctimeNsec = stInfo.ctimeNsec;
        m_configCache.cachedAtMs = nowMs;
        return m_configCache;
    }

    CachedConfig fresh;
    fresh.path = cfgPath;
    fresh.fileExists = true;
    fresh.dev = stInfo.dev;
    fresh.ino = stInfo.ino;
    fresh.fileSize = stInfo.fileSize;
    fresh.mtimeSec = stInfo.mtimeSec;
    fresh.mtimeNsec = stInfo.mtimeNsec;
    fresh.ctimeSec = stInfo.ctimeSec;
    fresh.ctimeNsec = stInfo.ctimeNsec;
    fresh.cachedAtMs = nowMs;
    fresh.contentHash = hash;
    fresh.initialized = true;
    fresh.enabledActions = defaultEnabledActions();
    fresh.dolphinTopLevel = true;
    fresh.dolphinFlatMenu = false;

    const QString content = QString::fromUtf8(rawBytes);
    const QStringList lines = content.split(QLatin1Char('\n'));

    QString currentSection;
    QString activeArrayKey;
    QStringList parsedEnabled;
    QStringList parsedPinned;
    bool seenEnabled = false;
    bool seenPinned = false;

    for (const QString &rawLine : lines) {
        const QString line = stripTomlComment(rawLine);
        if (line.isEmpty()) {
            continue;
        }

        if (activeArrayKey.isEmpty()
            && line.startsWith(QLatin1Char('['))
            && line.endsWith(QLatin1Char(']'))) {
            currentSection = line.mid(1, line.size() - 2).trimmed();
            continue;
        }

        if (currentSection == QLatin1String("context_menu")) {
            if (!activeArrayKey.isEmpty()) {
                QStringList &dest = (activeArrayKey == QLatin1String("pinned_actions"))
                    ? parsedPinned
                    : parsedEnabled;
                if (parseTomlArrayChunk(line, dest)) {
                    activeArrayKey.clear();
                }
                continue;
            }

            const qsizetype eqIdx = line.indexOf(QLatin1Char('='));
            if (eqIdx <= 0) {
                continue;
            }
            const QString key = line.left(eqIdx).trimmed();
            const QString val = line.mid(eqIdx + 1).trimmed();

            if (key == QLatin1String("enabled_actions")
                || key == QLatin1String("pinned_actions")) {
                const qsizetype openBracket = val.indexOf(QLatin1Char('['));
                if (openBracket < 0) {
                    continue;
                }
                const bool isPinned = (key == QLatin1String("pinned_actions"));
                QStringList &dest = isPinned ? parsedPinned : parsedEnabled;
                dest.clear();
                if (isPinned) {
                    seenPinned = true;
                } else {
                    seenEnabled = true;
                }
                const QStringView afterOpen = QStringView(val).mid(openBracket + 1);
                if (!parseTomlArrayChunk(afterOpen, dest)) {
                    activeArrayKey = key;
                }
            } else if (key == QLatin1String("dolphin_top_level")) {
                fresh.dolphinTopLevel = (val.compare(QLatin1String("true"), Qt::CaseInsensitive) == 0);
            } else if (key == QLatin1String("dolphin_flat_menu")) {
                fresh.dolphinFlatMenu = (val.compare(QLatin1String("true"), Qt::CaseInsensitive) == 0);
            }
            continue;
        }

        if (currentSection == QLatin1String("general")) {
            const qsizetype eqIdx = line.indexOf(QLatin1Char('='));
            if (eqIdx <= 0) {
                continue;
            }
            const QString key = line.left(eqIdx).trimmed();
            const QString val = line.mid(eqIdx + 1).trimmed();
            if (key == QLatin1String("language")) {
                const QString parsed = unquoteTomlString(val).trimmed().toLower();
                fresh.language = (parsed == QLatin1String("auto")) ? QString() : parsed;
            }
        }
    }

    if (seenEnabled) {
        fresh.enabledActions.clear();
        fresh.enabledActions.reserve(parsedEnabled.size());
        for (const QString &id : parsedEnabled) {
            fresh.enabledActions.insert(id);
        }
    }

    if (seenPinned) {
        QSet<QString> seen;
        for (const QString &id : parsedPinned) {
            if (!seen.contains(id)) {
                seen.insert(id);
                fresh.pinnedActions.append(id);
            }
        }
    }

    m_configCache = std::move(fresh);
    return m_configCache;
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

    const CachedConfig &cfg = loadConfigCached();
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
            if (isRedundantTarget(action.id, singleExt)) {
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
