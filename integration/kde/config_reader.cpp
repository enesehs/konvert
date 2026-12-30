#include "config_reader.h"
#include "actions_data.h"

#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QStandardPaths>
#include <QStringView>

#include <cmath>
#include <utility>

#ifdef Q_OS_UNIX
#include <sys/stat.h>
#endif

namespace konvert::dolphin {

namespace {

constexpr qint64 kMaxConfigBytes = 1024 * 1024; // 1 MiB safety cap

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

QString normalizeActionId(QString id)
{
    id = id.trimmed();
    if (id == QLatin1String("discord_8mb_video")
        || id == QLatin1String("discord_20mb_video")) {
        return QStringLiteral("discord_video");
    }
    if (id == QLatin1String("discord_8mb_photo")
        || id == QLatin1String("discord_20mb_photo")) {
        return QStringLiteral("discord_photo");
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
                    item.append(nxt);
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

const CachedConfig &loadConfigCached(CachedConfig &cache)
{
    const QString cfgPath = resolveConfigPath();
    const ConfigFileStat stInfo = statConfigFile(cfgPath);
    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();

    if (!stInfo.exists) {
        if (cache.initialized
            && cache.path == cfgPath
            && !cache.fileExists) {
            return cache;
        }
        CachedConfig emptyCfg;
        emptyCfg.path = cfgPath;
        emptyCfg.fileExists = false;
        emptyCfg.cachedAtMs = nowMs;
        emptyCfg.initialized = true;
        emptyCfg.enabledActions = defaultEnabledActions();
        emptyCfg.dolphinTopLevel = true;
        emptyCfg.dolphinFlatMenu = false;
        cache = std::move(emptyCfg);
        return cache;
    }

    const bool withinSafetyWindow =
        (stInfo.mtimeMs >= 0 && std::abs(nowMs - stInfo.mtimeMs) <= 1500)
        || (cache.initialized && std::abs(nowMs - cache.cachedAtMs) <= 1500
            && stInfo.mtimeNsec == 0);

    if (cache.initialized
        && cache.path == cfgPath
        && cache.fileExists
        && !withinSafetyWindow
        && cache.dev == stInfo.dev
        && cache.ino == stInfo.ino
        && cache.fileSize == stInfo.fileSize
        && cache.mtimeSec == stInfo.mtimeSec
        && cache.mtimeNsec == stInfo.mtimeNsec
        && cache.ctimeSec == stInfo.ctimeSec
        && cache.ctimeNsec == stInfo.ctimeNsec) {
        return cache;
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
        cache = std::move(fallback);
        return cache;
    }

    const QByteArray rawBytes = file.read(kMaxConfigBytes);
    const QByteArray hash = QCryptographicHash::hash(rawBytes, QCryptographicHash::Sha256);

    if (cache.initialized
        && cache.path == cfgPath
        && cache.fileExists
        && cache.contentHash == hash) {
        cache.dev = stInfo.dev;
        cache.ino = stInfo.ino;
        cache.fileSize = stInfo.fileSize;
        cache.mtimeSec = stInfo.mtimeSec;
        cache.mtimeNsec = stInfo.mtimeNsec;
        cache.ctimeSec = stInfo.ctimeSec;
        cache.ctimeNsec = stInfo.ctimeNsec;
        cache.cachedAtMs = nowMs;
        return cache;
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
        seen.reserve(parsedPinned.size());
        fresh.pinnedActions.reserve(parsedPinned.size());
        for (const QString &id : parsedPinned) {
            if (!seen.contains(id)) {
                seen.insert(id);
                fresh.pinnedActions.append(id);
            }
        }
    }

    cache = std::move(fresh);
    return cache;
}

} // namespace konvert::dolphin
