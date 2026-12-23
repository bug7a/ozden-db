/* Bismillah */

/*

texts.js - the website of Ozden DB v0.4

THE TEXTS OF THE SITE, in English (the default) and Turkish (?lang=tr). The English text is the source: a change
there is carried over to Turkish in the same commit. The app itself is in English: its names (Save, Commit,
Roll back, History...) stay English in the Turkish texts too. The numbers (the version, the sizes of the files) are
in SITE_CONFIG (site.js), not here. The keys of nav are the keys of the sections too (SITE_CONFIG.navSections).

Started Date: December 2026
Webpage: https://bug7a.github.io/ozden-db/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const SITE_TEXTS = {

    en: {
        pageTitle: "Ozden DB – a small, free MySQL, PostgreSQL and SQLite editor",
        metaDescription: "A small (4–7 MB), free, open-source editor of MySQL, PostgreSQL and SQLite for macOS, Windows and Linux: tables, safe edits in one transaction, SQL, SSH tunnels. Try it in your browser.",
        nav: { features: "Features", data: "Your data", download: "Download", source: "GitHub", sourceHint: "The source code on GitHub", language: "Türkçe", languageHint: "Bu sayfa Türkçe", menu: "Sections" },

        hero: {
            title: "Your database, in a quiet window",
            text: "A small, free editor of MySQL, PostgreSQL and SQLite for macOS, Windows and Linux: a download of 4 to 7 MB, with defaults that keep your data safe.",
            downloadFor: "Download for {system}",
            download: "Download",
            source: "Source code",
            meta: "Version {version} · Free and open source (Apache 2.0) · No account, no tracking",
        },

        why: {
            label: "Why Ozden DB",
            items: [
                { icon: "download", title: "4 to 7 MB", text: "The whole download: the window is the web view of your system, the work is done in Rust." },
                { icon: "done", title: "All or nothing", text: "Save writes every change in one transaction. When one fails, none is written." },
                { icon: "lock", title: "Never written over", text: "A cell another session changed after you read it stops the Save: that work is not lost." },
                { icon: "alert", title: "Asked first", text: "An UPDATE of every row, a transaction left open, an unknown SSH server: each waits for your yes." },
            ],
        },

        demo: {
            label: "Live demo",
            note: "The real window of the app, running in your browser with sample data: a small shop, the same on MySQL, PostgreSQL and SQLite. Nothing is sent anywhere.",
            click: "Click to try it",
            open: "Open in a window of its own",
            narrow: "On a narrow screen this is only a picture: the window needs a wider one.",
            kinds: "The kind of database of the demo",
        },

        features: {
            title: "What it does",
            intro: "The everyday work with a MySQL, PostgreSQL or SQLite database, in a window that follows the light or dark look of your system, or the theme and the text size you choose in Settings.",
            items: [
                { icon: "server", title: "Connections", text: "A MySQL or PostgreSQL server, or a SQLite file (a double-click on it opens it; Try a sample opens a small shop the app makes). A server with TLS; its password stays in the store of the system (Keychain, Credential Manager, Secret Service) or is asked each time: never in a file." },
                { icon: "lock", title: "SSH tunnel", text: "Reach a server through SSH with a key file, a password or the SSH agent of your computer. A server met for the first time shows its fingerprint and waits for your yes; a changed key is refused." },
                { icon: "table", title: "The rows of a table", text: "500 rows a page, a WHERE condition, sorting by a column; right-click a value to see only its rows, stop a page that takes long. Select rows and copy them into a spreadsheet. Big numbers, decimals and dates are shown exactly as the server wrote them." },
                { icon: "filter", title: "Conditions without SQL", text: "Choose a column, what you ask of it and the value: each condition is a row, with AND, OR and parentheses. The SQL is shown while you choose, and a condition you wrote by hand stays as you wrote it." },
                { icon: "edit", title: "Editing", text: "Double-click a cell, add a row, mark one to delete. A cell takes only what its column takes: a date from a calendar, a value from its list, a row of the table it points at, a file or a picture for binary data. The changes stay colored until Save writes them all in one transaction; Undo takes them back step by step, Show SQL lists the statements first. A JSON value opens indented, as text or as a table, and its big numbers are never rounded." },
                { icon: "query", title: "SQL", text: "An editor that offers your tables, your columns and the functions of your database as you type, with find and replace. Run the selection or all of it, stop a long query, find it again in History." },
                { icon: "columns", title: "Structure", text: "Make a table, add a column or an index, rename or drop a table. Every dialog shows the statement before it runs." },
                { icon: "link", title: "Foreign keys", text: "Right-click a cell to open the row it points at, or the rows that point at it, each in a tab of its own." },
                { icon: "database", title: "A whole database", text: "Export it into one SQL file that is all of one moment, and import that file into a new database: an error or a Stop leaves nothing behind. Make a new database, or drop one: the window says how many tables and rows go, and you write its name." },
                { icon: "swap", title: "Import and export", text: "A CSV file into a table, in one transaction. A table or the result of a query into CSV or SQL INSERT statements, a table with its CREATE TABLE too." },
                { icon: "eye", title: "Read-only connection", text: "Lock the connection of a live server: its rows are only read, and the SQL tab runs only what reads. On a server the sure lock is still a user that may only read." },
                { icon: "history", title: "Tabs that come back", text: "Your tables (with their condition) and your SQL tabs (with their text) open again with the connection." },
            ],
        },

        data: {
            title: "Your data comes first",
            intro: "Ozden DB writes only what you ask it to write, and it is careful with it.",
            items: [
                { title: "One transaction", text: "Save writes every change in one transaction, each row found by its primary key. When one change fails, none is written." },
                { title: "No lost work", text: "A cell another session changed after you read it stops the Save, and the error names the row and the column." },
                { title: "No quiet changes", text: "A value MySQL would change (\"abc\" in a number, a text too long for its column) is refused, also on a server that is not strict." },
                { title: "Asked first", text: "A delete that reaches other tables (ON DELETE CASCADE), and an UPDATE or DELETE in the SQL tab that may change every row, wait for your yes." },
                { title: "Transactions in view", text: "A transaction you open stays with its SQL tab, with Commit and Roll back on it. Closing asks first; whatever ends it rolls it back, never commits it." },
                { title: "Reading never writes", text: "Browsing, the tree and an export only read. A change of the structure is a statement the app writes from what it read, shown before it runs." },
            ],
            note: "A database is precious all the same: back it up before you change the data of a live server (the app can export the whole database). The app is given as it is, without a warranty (Apache License 2.0).",
        },

        download: {
            title: "Download",
            intro: "Free, for macOS, Windows and Linux. Version {version}.",
            servers: "Tested with MySQL 8.0 and 8.4, MariaDB 10.11 and 11.4, PostgreSQL 14, 16, 17 and 18, and SQLite.",
            systems: { mac: "macOS", windows: "Windows", linux: "Linux" },
            files: {
                macArm: "Apple Silicon",
                macIntel: "Intel",
                windowsSetup: "Installer",
                windowsMsi: "Windows Installer package",
                linuxDeb: "Debian package",
                linuxRpm: "RPM package",
                linuxAppImage: "AppImage",
            },
            notes: {
                mac: "The app is not signed with a certificate yet, so macOS asks once: when it says \"Ozden DB can't be opened\", open System Settings → Privacy & Security and press Open Anyway.",
                windows: "From the Microsoft Store it installs with no SmartScreen step and updates by itself. The setup files are not signed with a certificate yet: when SmartScreen says \"Windows protected your PC\", press More info, then Run anyway.",
                linux: "From the Snap Store it updates by itself; to keep passwords, use the keys of ~/.ssh and open files on a USB drive, connect its permissions once: sudo snap connect ozden-db:password-manager-service (then :ssh-keys and :removable-media). The files were tried on Ubuntu 22.04 and 24.04. The AppImage carries its own WebKitGTK, so it is larger; give it the right to run: chmod +x Ozden*.AppImage",
            },
            sample: "A sample database to try it with: sample-shop.sqlite (the app opens the same shop with Try a sample)",
            stores: { windows: "Microsoft Store", linux: "Snap Store" },
            allVersions: "All the versions and their notes, on GitHub",
            sourceTitle: "Or build it from the source",
            sourceText: "With Rust 1.90 or newer and the Tauri CLI:",
            sourceComment: "# the installer of this system, in target/release/bundle/",
            copy: "Copy the commands",
            copied: "Copied",
        },

        made: {
            title: "Made with",
            intro: "The window of Ozden DB is a page written with basic.js and the OzdenUI components in their minimal look. This site is made of the same files.",
            items: [
                { name: "basic.js", text: "The whole window in plain JavaScript: no markup, no CSS to write, no build step." },
                { name: "OzdenUI", text: "The components: the grid, the SQL editor with its completion, the dialogs, the tabs." },
                { name: "OzdenUI for Tauri", text: "The template of a desktop app like this one. Start your own app from it." },
                { name: "OzdenUI skill", text: "Teaches your AI coding tool (Claude Code, Codex, Cursor...) to build interfaces with OzdenUI." },
                { name: "Tauri and Rust", text: "The desktop app, and the work with the database." },
            ],
        },

        footer: {
            author: "Made by Buğra Özden",
            ai: "Developed with the help of Claude Code (Anthropic)",
            license: "Apache License 2.0",
            source: "Source code",
        },
    },

    tr: {
        pageTitle: "Ozden DB – küçük, ücretsiz MySQL, PostgreSQL ve SQLite editörü",
        metaDescription: "macOS, Windows ve Linux için küçük (4-7 MB), ücretsiz, açık kaynak MySQL, PostgreSQL ve SQLite editörü: tablolar, tek transaction'da güvenli düzenleme, SQL, SSH tüneli. Tarayıcıda deneyin.",
        nav: { features: "Özellikler", data: "Verileriniz", download: "İndir", source: "GitHub", sourceHint: "GitHub'da kaynak kod", language: "English", languageHint: "This page in English", menu: "Bölümler" },

        hero: {
            title: "Veritabanınız, sakin bir pencerede",
            text: "macOS, Windows ve Linux için küçük, ücretsiz bir MySQL, PostgreSQL ve SQLite editörü: 4-7 MB'lık bir indirme, verinizi koruyan varsayılanlarla.",
            downloadFor: "{system} için indir",
            download: "İndir",
            source: "Kaynak kod",
            meta: "Sürüm {version} · Ücretsiz ve açık kaynak (Apache 2.0) · Hesap yok, izleme yok",
        },

        why: {
            label: "Neden Ozden DB",
            items: [
                { icon: "download", title: "4-7 MB", text: "İndirmenin tamamı: pencere sisteminizin web görünümü, iş Rust'ta yapılır." },
                { icon: "done", title: "Ya hepsi ya hiçbiri", text: "Save her değişikliği tek transaction'da yazar. Biri başarısız olursa hiçbiri yazılmaz." },
                { icon: "lock", title: "Üzerine yazılmaz", text: "Siz okuduktan sonra başka bir oturumun değiştirdiği hücre Save'i durdurur: o iş kaybolmaz." },
                { icon: "alert", title: "Önce sorulur", text: "Her satırı değiştiren bir UPDATE, açık kalan bir transaction, tanınmayan bir SSH sunucusu: hepsi onayınızı bekler." },
            ],
        },

        demo: {
            label: "Canlı demo",
            note: "Uygulamanın gerçek penceresi, tarayıcınızda örnek verilerle çalışıyor: küçük bir mağaza, MySQL, PostgreSQL ve SQLite'ta aynı. Hiçbir şey bir yere gönderilmez. Pencere İngilizce.",
            click: "Denemek için tıklayın",
            open: "Kendi penceresinde açın",
            narrow: "Dar bir ekranda bu yalnızca bir resim: pencere daha geniş bir ekran ister.",
            kinds: "Demonun veritabanı türü",
        },

        features: {
            title: "Neler yapar",
            intro: "Bir MySQL, PostgreSQL ya da SQLite veritabanıyla günlük iş, sisteminizin açık ya da koyu görünümüne ya da Ayarlar'da seçtiğiniz temaya ve yazı boyutuna uyan bir pencerede.",
            items: [
                { icon: "server", title: "Bağlantılar", text: "Bir MySQL ya da PostgreSQL sunucusu, ya da bir SQLite dosyası (çift tıklayınca açılır; Try a sample, uygulamanın yaptığı küçük bir dükkânı açar). TLS'li bir sunucu; şifresi sistemin deposunda durur (Anahtar Zinciri, Kimlik Bilgileri Yöneticisi, Secret Service) ya da her seferinde sorulur: asla bir dosyada değil." },
                { icon: "lock", title: "SSH tüneli", text: "Bir sunucuya SSH üzerinden, bir anahtar dosyasıyla, şifreyle ya da bilgisayarınızın SSH agent'ıyla ulaşın. İlk kez görülen sunucu parmak izini gösterir ve onayınızı bekler; değişmiş bir anahtar reddedilir." },
                { icon: "table", title: "Tablonun satırları", text: "Sayfa başına 500 satır, bir WHERE koşulu, bir sütuna göre sıralama; bir değere sağ tıklayıp yalnızca onun satırlarını görün, uzun süren bir sayfayı durdurun. Satırları seçip bir tabloya (Excel, Numbers) kopyalayın. Büyük sayılar, ondalıklar ve tarihler sunucunun yazdığı gibi gösterilir." },
                { icon: "filter", title: "SQL yazmadan koşul", text: "Sütunu, ondan ne istediğinizi ve değeri seçin: her koşul bir satırdır; AND, OR ve parantezlerle. Siz seçerken SQL'i gösterilir, elle yazdığınız koşul yazdığınız gibi kalır." },
                { icon: "edit", title: "Düzenleme", text: "Bir hücreye çift tıklayın, bir satır ekleyin, birini silmek için işaretleyin. Hücre yalnız sütununun aldığını alır: tarih takvimden, değer listesinden, gösterdiği tablonun bir satırı, ikili veri için bir dosya ya da resim. Değişiklikler, Save hepsini tek bir transaction'da yazana kadar renkli kalır; Undo onları adım adım geri alır, Show SQL önce ifadelerini gösterir. Bir JSON değeri girintili açılır, metin ya da tablo olarak düzenlenir; büyük sayıları hiç yuvarlanmaz." },
                { icon: "query", title: "SQL", text: "Yazarken tablolarınızı, sütunlarınızı ve veritabanınızın fonksiyonlarını öneren, bul ve değiştir özelliği olan bir editör. Seçili kısmı ya da hepsini çalıştırın, uzun bir sorguyu durdurun, History'de yeniden bulun." },
                { icon: "columns", title: "Yapı", text: "Bir tablo yapın, bir sütun ya da indeks ekleyin, bir tabloyu yeniden adlandırın ya da silin. Her pencere, ifadeyi çalıştırmadan önce gösterir." },
                { icon: "link", title: "Yabancı anahtarlar", text: "Bir hücreye sağ tıklayıp gösterdiği satırı ya da onu gösteren satırları açın; her biri kendi sekmesinde." },
                { icon: "database", title: "Bütün bir veritabanı", text: "Hepsi aynı ana ait tek bir SQL dosyasına aktarın, o dosyayı yeni bir veritabanına geri alın: bir hata ya da Stop geride hiçbir şey bırakmaz. Yeni bir veritabanı yapın ya da birini silin: pencere kaç tablonun ve satırın gideceğini söyler, adını siz yazarsınız." },
                { icon: "swap", title: "İçe ve dışa aktarma", text: "Bir CSV dosyası bir tabloya, tek transaction'da. Bir tablo ya da bir sorgunun sonucu CSV'ye ya da SQL INSERT ifadelerine; bir tablo CREATE TABLE'ıyla da." },
                { icon: "eye", title: "Salt okunur bağlantı", text: "Canlı bir sunucunun bağlantısını kilitleyin: satırları yalnızca okunur, SQL sekmesi yalnızca okuyanı çalıştırır. Sunucuda kesin kilit yine de yalnızca okuyabilen bir kullanıcıdır." },
                { icon: "history", title: "Geri gelen sekmeler", text: "Tablolarınız (koşuluyla) ve SQL sekmeleriniz (metniyle) bağlantıyla birlikte yeniden açılır." },
            ],
        },

        data: {
            title: "Önce verileriniz",
            intro: "Ozden DB yalnızca yazmasını istediğinizi yazar ve bunu dikkatle yapar.",
            items: [
                { title: "Tek transaction", text: "Save her değişikliği tek bir transaction'da yazar; her satır birincil anahtarıyla bulunur. Bir değişiklik başarısız olursa hiçbiri yazılmaz." },
                { title: "Kaybolan iş yok", text: "Siz okuduktan sonra başka bir oturumun değiştirdiği hücre Save'i durdurur; hata satırı ve sütunu söyler." },
                { title: "Sessiz değişiklik yok", text: "MySQL'in değiştireceği bir değer (bir sayıda \"abc\", sütununa sığmayan bir metin) reddedilir; katı olmayan bir sunucuda da." },
                { title: "Önce sorulur", text: "Başka tablolara uzanan bir silme (ON DELETE CASCADE) ve SQL sekmesinde her satırı değiştirebilecek bir UPDATE ya da DELETE onayınızı bekler." },
                { title: "Göz önünde transaction", text: "Açtığınız transaction SQL sekmesinde kalır, üstünde Commit ve Roll back ile. Kapatmadan önce sorulur; onu bitiren her şey geri alır, asla commit etmez." },
                { title: "Okumak hiç yazmaz", text: "Göz atmak, ağaç ve dışa aktarma yalnızca okur. Yapı değişikliği, uygulamanın okuduğundan yazdığı ve çalıştırmadan önce gösterdiği bir ifadedir." },
            ],
            note: "Yine de veritabanı değerlidir: canlı bir sunucunun verisini değiştirmeden önce yedeğini alın (uygulama bütün veritabanını dışa aktarabilir). Uygulama olduğu gibi, garantisiz verilir (Apache Lisansı 2.0).",
        },

        download: {
            title: "İndir",
            intro: "macOS, Windows ve Linux için ücretsiz. Sürüm {version}.",
            servers: "MySQL 8.0 ve 8.4, MariaDB 10.11 ve 11.4, PostgreSQL 14, 16, 17 ve 18 ve SQLite ile denendi.",
            systems: { mac: "macOS", windows: "Windows", linux: "Linux" },
            files: {
                macArm: "Apple Silicon",
                macIntel: "Intel",
                windowsSetup: "Kurulum",
                windowsMsi: "Windows Installer paketi",
                linuxDeb: "Debian paketi",
                linuxRpm: "RPM paketi",
                linuxAppImage: "AppImage",
            },
            notes: {
                mac: "Uygulama henüz bir sertifikayla imzalı değil, bu yüzden macOS bir kez sorar: \"Ozden DB açılamıyor\" derse Sistem Ayarları → Gizlilik ve Güvenlik'i açın ve Yine de Aç'a basın.",
                windows: "Microsoft Store'dan kurulunca SmartScreen adımı olmaz ve kendiliğinden güncellenir. Kurulum dosyaları henüz bir sertifikayla imzalı değil: SmartScreen \"Windows bilgisayarınızı korudu\" derse Ek bilgi'ye, sonra Yine de çalıştır'a basın.",
                linux: "Snap Store'dan kurulunca kendiliğinden güncellenir; şifreleri saklamak, ~/.ssh anahtarlarını kullanmak ve USB diskteki dosyaları açmak için izinlerini bir kez bağlayın: sudo snap connect ozden-db:password-manager-service (sonra :ssh-keys ve :removable-media). Dosyalar Ubuntu 22.04 ve 24.04'te denendi. AppImage kendi WebKitGTK'sını taşır, bu yüzden daha büyüktür; çalışma izni verin: chmod +x Ozden*.AppImage",
            },
            sample: "Denemek için örnek bir veritabanı: sample-shop.sqlite (uygulama aynı dükkânı Try a sample ile açar)",
            stores: { windows: "Microsoft Store", linux: "Snap Store" },
            allVersions: "Bütün sürümler ve notları GitHub'da",
            sourceTitle: "Ya da kaynaktan derleyin",
            sourceText: "Rust 1.90 ya da daha yenisi ve Tauri CLI ile:",
            sourceComment: "# bu sistemin kurulum dosyası, target/release/bundle/ içinde",
            copy: "Komutları kopyala",
            copied: "Kopyalandı",
        },

        made: {
            title: "Neyle yapıldı",
            intro: "Ozden DB'nin penceresi basic.js ile ve OzdenUI komponentlerinin minimal görünümüyle yazılmış bir sayfa. Bu site de aynı dosyalardan yapıldı.",
            items: [
                { name: "basic.js", text: "Bütün pencere düz JavaScript'le: HTML yok, yazılacak CSS yok, derleme adımı yok." },
                { name: "OzdenUI", text: "Komponentler: tablo, tamamlamalı SQL editörü, pencereler, sekmeler." },
                { name: "OzdenUI for Tauri", text: "Bunun gibi bir masaüstü uygulamasının şablonu. Kendi uygulamanızı ondan başlatın." },
                { name: "OzdenUI skill", text: "Yapay zekâ kodlama aracınıza (Claude Code, Codex, Cursor...) OzdenUI ile arayüz yapmayı öğretir." },
                { name: "Tauri ve Rust", text: "Masaüstü uygulaması ve veritabanıyla yapılan iş." },
            ],
        },

        footer: {
            author: "Yapan: Buğra Özden",
            ai: "Claude Code (Anthropic) yardımıyla geliştirildi",
            license: "Apache Lisansı 2.0",
            source: "Kaynak kod",
        },
    },

};
