#pragma once

#include <QDialog>
#include <QStringList>
#include "configmanager.h"

class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QPushButton;
class QSpinBox;
class QWidget;

class QuickConvertDialog : public QDialog {
    Q_OBJECT

public:
    enum class Mode {
        QuickConvert,
        BatchQueue
    };

    enum class FileCategory {
        Photo,
        Video,
        Audio,
        Document,
        Subtitle,
        Unsupported
    };

    explicit QuickConvertDialog(Mode mode, const QStringList &files, QWidget *parent = nullptr);
    ~QuickConvertDialog() override = default;

    static FileCategory categorizePath(const QString &path);
    static QString dedupKeyForPath(const QString &path);
    static QStringList buildBatchAddArgs(const QStringList &paths);
    static QStringList buildBatchRemoveArgs(const QStringList &paths);

    QStringList buildConversionArgs() const;
    const QStringList& files() const { return m_files; }

private slots:
    void onAddFiles();
    void onRemoveSelected();
    void onClearQueue();
    void onConvertNow();
    void updateConvertButtonState();

private:
    void setupUi();
    void populateQueueList();
    void refreshCategories();
    void updateDocumentTargetOptions(bool hasPdfDoc, bool hasOfficeDoc);
    QWidget* createCard(const QString &title, QWidget *contentWidget);

    Mode m_mode;
    QStringList m_files;
    ConfigManager m_config;
    QString m_lang;

    int m_photoCount = 0;
    int m_videoCount = 0;
    int m_audioCount = 0;
    int m_docCount = 0;
    int m_subCount = 0;
    int m_unsupportedCount = 0;

    QLabel *m_summaryLabel = nullptr;

    // Batch Queue widgets
    QListWidget *m_queueList = nullptr;
    QCheckBox *m_clearOnStartCheck = nullptr;

    // Target format rows & combos
    QWidget *m_targetsCard = nullptr;
    QWidget *m_photoRow = nullptr;
    QComboBox *m_photoTargetCombo = nullptr;
    QWidget *m_videoRow = nullptr;
    QComboBox *m_videoTargetCombo = nullptr;
    QWidget *m_audioRow = nullptr;
    QComboBox *m_audioTargetCombo = nullptr;
    QWidget *m_docRow = nullptr;
    QComboBox *m_docTargetCombo = nullptr;
    QWidget *m_subRow = nullptr;
    QComboBox *m_subTargetCombo = nullptr;

    // One-shot overrides
    QSpinBox *m_qualitySpin = nullptr;
    QSpinBox *m_crfSpin = nullptr;
    QComboBox *m_namingCombo = nullptr;
    QCheckBox *m_deleteOriginalCheck = nullptr;
    QCheckBox *m_skipSameExtCheck = nullptr;
    QCheckBox *m_skipIfLargerCheck = nullptr;
    QCheckBox *m_forceCheck = nullptr;
    QLineEdit *m_outputDirEdit = nullptr;

    QPushButton *m_convertBtn = nullptr;
};
