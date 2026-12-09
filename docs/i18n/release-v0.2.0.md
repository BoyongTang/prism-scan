# prism-scan v0.2.0

## English

`prism query` now searches a set of rotated logs in argument order. Plain NDJSON, gzip and Zstandard files can share one query. `--limit N` selects the first N matching input records across the whole set, including when the query projects fields or computes statistics.

```sh
prism query '.status >= 500' yesterday.ndjson.gz today.ndjson.zst --limit 5
prism query 'exists(.errors[0].code) | select(.service, .errors[0].code)' app.ndjson
prism query '.status >= 500 | group_by(.service) | count' 'logs/*.ndjson*'
```

- Queries can access array indices, select fields into an output object and count groups. Numeric statistics use compensated summation. The executor shares field traversal across predicates and aggregates and preserves input order when workers run in parallel.
- Regular compressed files overlap decoding with evaluation. Stdin and named pipes can return the requested matches while the writer stays open. Within one command, eligible files reuse the GPU device and pipelines. The native Metal scanner now handles long runs of backslashes in linear total work.
- **Upgrade from v0.1.0.** Both `prism` and `prism-cli` are included. Existing query text and JSON output fields remain compatible. Rust code that constructs a `prism_query::ast::FieldPath` directly now uses `Segment::Key` for object keys and `Segment::Index` for array indices.

**Downloads.** Choose the archive for your OS and CPU and download `SHA256SUMS`. On macOS, run `shasum -a 256 ARCHIVE`. On Linux, use `sha256sum ARCHIVE`. In Windows PowerShell, use `Get-FileHash -Algorithm SHA256 ARCHIVE`. Replace `ARCHIVE` with the file you downloaded. Compare the digest with the entry for that exact filename before extracting the archive. Then run `prism --version` and `prism --lang en query --help` from your PATH.

| Platform | Release archive |
| --- | --- |
| Apple Silicon macOS | [prism-aarch64-apple-darwin.tar.gz](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-apple-darwin.tar.gz) |
| Linux ARM64, glibc | [prism-aarch64-unknown-linux-gnu.tar.gz](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-aarch64-unknown-linux-gnu.tar.gz) |
| Linux x86-64, glibc | [prism-x86_64-unknown-linux-gnu.tar.gz](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-unknown-linux-gnu.tar.gz) |
| Windows x86-64 | [prism-x86_64-pc-windows-msvc.zip](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/prism-x86_64-pc-windows-msvc.zip) |

[SHA256SUMS](https://github.com/BoyongTang/prism-scan/releases/download/v0.2.0/SHA256SUMS) · [Guides in 41 languages](https://github.com/BoyongTang/prism-scan/blob/v0.2.0/docs/i18n/README.md)

**Performance.** On an Apple M5 Pro with 48 GiB unified memory and 16 KiB pages, a 1 GiB auth-error query with ordered output took **143.220 ms** in the new query implementation and **264.220 ms** in v0.1.0. A separate before/after test of the limit changes used a 128 MiB fixture with one match every 8,192 rows. Reading the first 100 matches from gzip and aggregating them took **42.718 ms** after the changes and **230.630 ms** on the earlier development build. Both comparisons used the median of five paired whole-process measurements and verified the results. [Inputs, exact revisions, individual timings and reproduction commands](https://github.com/BoyongTang/prism-scan/blob/v0.2.0/docs/bench-query-metal.md)

## 简体中文

一条查询现在可以按参数顺序处理多个轮转日志，混合读取普通 NDJSON、gzip 和 Zstandard。上面的第一条命令会输出两份日志中最先命中的五条记录，第二条取出服务名和第一个错误码，第三条按服务统计错误数。`--limit N` 在投影或聚合之前，对所有输入的匹配记录统一计数。

普通压缩文件可在后台解压的同时并行求值。对于 stdin 和命名管道，达到限额即可返回，写端可以保持打开。同一条命令会在符合条件的文件之间复用 GPU 设备和计算管线。原生 Metal 扫描连续反斜杠的总工作量现随输入长度线性增长。

**下载与升级。** 从上表选取对应平台的归档，并下载 SHA256SUMS。把上文校验命令中的 `ARCHIVE` 换成实际文件名，核对该文件的 SHA-256 后解压。两个命令 `prism` 和 `prism-cli` 均随包提供；加入 PATH 后可运行 `prism --lang zh-Hans query --help`。原有文本查询及 JSON 输出字段继续可用。直接构造 Rust `FieldPath` 的调用者需分别用 `Segment::Key` 和 `Segment::Index` 表示对象键和数组下标。[中文使用说明](https://github.com/BoyongTang/prism-scan/blob/v0.2.0/README.zh-CN.md) · [实测与复现](https://github.com/BoyongTang/prism-scan/blob/v0.2.0/docs/bench-query-metal.md)

## 繁體中文

`prism query` 可以依輸入順序查詢多個輪替日誌，包括 gzip 與 Zstandard 檔案。`--limit N` 取所有檔案中最先符合條件的 N 筆紀錄。現在可以指定陣列索引、選取輸出欄位，並以 `group_by(.service) | count` 統計各服務的筆數。原有的 `prism-cli` 指令仍可使用。

## العربية

يبحث `prism query` في عدة ملفات سجل بالترتيب المعطى، بما فيها ملفات gzip وZstandard. يختار `--limit N` أول N سجلات مطابقة عبر جميع الملفات. يمكنك الوصول إلى عناصر المصفوفة بالفهرس، واختيار الحقول المراد إخراجها، وحساب عدد السجلات لكل خدمة باستخدام `group_by(.service) | count`. يظل الأمر `prism-cli` متاحًا.

## Български

С `prism query` можете да обработите последователно няколко лог файла, включително gzip и Zstandard. `--limit N` избира първите N съвпадащи записа общо за всички файлове. Заявките поддържат индекси в масиви, избор на изходни полета и броене по услуги чрез `group_by(.service) | count`. Командата `prism-cli` също е налична.

## বাংলা

`prism query` একাধিক লগ ফাইল প্রদত্ত ক্রমে পড়তে পারে, এমনকি সেগুলি gzip বা Zstandard দিয়ে সংকুচিত হলেও। `--limit N` সব ফাইল মিলিয়ে শর্ত মেলে এমন প্রথম Nটি রেকর্ড বেছে নেয়। অ্যারের সূচক দিয়ে মান পড়া, আউটপুটের ক্ষেত্র বেছে নেওয়া এবং `group_by(.service) | count` দিয়ে প্রতি পরিষেবার রেকর্ড গোনা যায়। আগের `prism-cli` কমান্ডটিও ব্যবহার করা যায়।

## Català

`prism query` llegeix diversos fitxers de registre en l’ordre indicat, inclosos els comprimits amb gzip o Zstandard. `--limit N` selecciona els primers N registres coincidents del conjunt. Les consultes admeten índexs de matriu, selecció de camps de sortida i recomptes per servei amb `group_by(.service) | count`. L’ordre `prism-cli` continua disponible.

## Čeština

`prism query` zpracuje více souborů protokolu v zadaném pořadí, včetně souborů gzip a Zstandard. Přepínač `--limit N` vybere prvních N odpovídajících záznamů napříč soubory. V dotazu lze použít index pole, vybrat výstupní položky a pomocí `group_by(.service) | count` spočítat záznamy pro každou službu. Příkaz `prism-cli` zůstává k dispozici.

## Dansk

`prism query` kan læse flere logfiler i den angivne rækkefølge, også gzip- og Zstandard-filer. `--limit N` vælger de første N matchende poster på tværs af filerne. Du kan slå op i et array med et indeks, vælge felter til output og tælle poster pr. tjeneste med `group_by(.service) | count`. Kommandoen `prism-cli` kan stadig bruges.

## Deutsch

`prism query` durchsucht mehrere Protokolldateien in der angegebenen Reihenfolge, auch mit gzip oder Zstandard komprimierte Dateien. `--limit N` wählt dateiübergreifend die ersten N Treffer aus. Abfragen unterstützen Array-Indizes, die Auswahl von Ausgabefeldern und mit `group_by(.service) | count` die Anzahl der Treffer je Dienst. Der bisherige Befehl `prism-cli` bleibt verfügbar.

## Ελληνικά

Το `prism query` διαβάζει πολλά αρχεία καταγραφής με τη σειρά που δίνονται, ακόμη και αν είναι συμπιεσμένα με gzip ή Zstandard. Η επιλογή `--limit N` κρατά τις πρώτες N εγγραφές που ταιριάζουν στο σύνολο των αρχείων. Τα ερωτήματα υποστηρίζουν δείκτες πίνακα, επιλογή πεδίων εξόδου και καταμέτρηση ανά υπηρεσία με `group_by(.service) | count`. Η εντολή `prism-cli` παραμένει διαθέσιμη.

## Español

`prism query` procesa varios archivos de registro en el orden indicado, incluidos los comprimidos con gzip o Zstandard. `--limit N` selecciona las primeras N coincidencias del conjunto. Las consultas permiten acceder a un elemento por su índice, elegir los campos de salida y contar registros por servicio con `group_by(.service) | count`. El comando `prism-cli` sigue disponible.

## Eesti

`prism query` loeb mitut logifaili etteantud järjekorras, sealhulgas gzipi või Zstandardiga tihendatud faile. `--limit N` valib kõigi failide peale kokku esimesed N sobivat kirjet. Päringus saab kasutada massiiviindekseid, valida väljundvälju ja lugeda käsuga `group_by(.service) | count` kirjeid teenuse kaupa. Käsk `prism-cli` on endiselt kasutatav.

## Suomi

`prism query` lukee useita lokitiedostoja annetussa järjestyksessä, myös gzip- ja Zstandard-pakattuja tiedostoja. `--limit N` valitsee kaikkien tiedostojen joukosta yhteensä N ensimmäistä osumaa. Kyselyissä voi käyttää taulukkoindeksejä, valita tulostettavat kentät ja laskea tietueet palveluittain komennolla `group_by(.service) | count`. Myös `prism-cli` on edelleen käytettävissä.

## Français

`prism query` parcourt plusieurs fichiers de journaux dans l’ordre indiqué, y compris les fichiers compressés avec gzip ou Zstandard. `--limit N` retient les N premiers enregistrements correspondants sur l’ensemble des fichiers. Une requête peut accéder à un élément de tableau par son indice, sélectionner les champs à afficher et compter les enregistrements par service avec `group_by(.service) | count`. La commande `prism-cli` reste disponible.

## Gaeilge

Léann `prism query` roinnt comhad loga san ord a thugtar, lena n-áirítear comhaid gzip agus Zstandard. Roghnaíonn `--limit N` an chéad N taifead a chomhlíonann an coinníoll sna comhaid ar fad le chéile. Is féidir innéacs eagair a úsáid, na réimsí aschuir a roghnú agus taifid a chomhaireamh de réir seirbhíse le `group_by(.service) | count`. Tá an t-ordú `prism-cli` ar fáil fós.

## עברית

הפקודה `prism query` קוראת כמה קובצי יומן לפי הסדר שניתן, כולל קבצים דחוסים ב־gzip או ב־Zstandard. האפשרות `--limit N` בוחרת את N הרשומות המתאימות הראשונות מכל הקבצים יחד. אפשר לגשת לאיבר במערך לפי אינדקס, לבחור שדות לפלט ולספור רשומות לפי שירות באמצעות `group_by(.service) | count`. גם הפקודה `prism-cli` עדיין זמינה.

## हिन्दी

`prism query` कई लॉग फ़ाइलों को दिए गए क्रम में पढ़ता है, जिनमें gzip और Zstandard से संपीड़ित फ़ाइलें भी शामिल हैं। `--limit N` सभी फ़ाइलों को मिलाकर शर्त पूरी करने वाले पहले N रिकॉर्ड चुनता है। क्वेरी में इंडेक्स से ऐरे का मान पढ़ सकते हैं, आउटपुट फ़ील्ड चुन सकते हैं और `group_by(.service) | count` से हर सेवा के रिकॉर्ड गिन सकते हैं। `prism-cli` कमांड भी उपलब्ध है।

## Hrvatski

`prism query` čita više datoteka zapisnika zadanim redoslijedom, uključujući datoteke sažete pomoću gzipa ili Zstandarda. `--limit N` odabire ukupno prvih N zapisa koji odgovaraju uvjetu. U upitu možete pristupiti elementu polja putem indeksa, odabrati izlazna polja i prebrojiti zapise po usluzi s pomoću izraza `group_by(.service) | count`. Naredba `prism-cli` i dalje je dostupna.

## Bahasa Indonesia

`prism query` membaca beberapa berkas log sesuai urutan masukan, termasuk berkas gzip dan Zstandard. `--limit N` memilih N rekaman pertama yang cocok dari keseluruhan berkas. Kueri dapat membaca elemen larik berdasarkan indeks, memilih kolom keluaran, dan menghitung rekaman per layanan dengan `group_by(.service) | count`. Perintah `prism-cli` tetap tersedia.

## Íslenska

`prism query` les margar annálaskrár í uppgefinni röð, þar á meðal skrár þjappaðar með gzip eða Zstandard. `--limit N` velur fyrstu N færslurnar sem uppfylla skilyrðið í skránum samanlagt. Hægt er að sækja stak úr fylki eftir vísi, velja reiti í úttaki og telja færslur eftir þjónustu með `group_by(.service) | count`. Skipunin `prism-cli` er enn tiltæk.

## Italiano

`prism query` legge più file di log nell’ordine indicato, compresi quelli compressi con gzip o Zstandard. `--limit N` seleziona i primi N record che soddisfano il filtro nell’insieme dei file. Le query consentono di accedere agli elementi di un array per indice, scegliere i campi in uscita e contare i record per servizio con `group_by(.service) | count`. Il comando `prism-cli` resta disponibile.

## 日本語

`prism query` は複数のログファイルを指定順に読み込みます。gzip と Zstandard のファイルもそのまま指定できます。`--limit N` は全ファイルを通して条件に合う最初の N 件を対象にします。配列の添字による参照、出力フィールドの選択、`group_by(.service) | count` によるサービス別の件数集計に対応しました。従来の `prism-cli` も引き続き使えます。

## 한국어

`prism query`는 gzip과 Zstandard로 압축된 파일을 포함해 여러 로그 파일을 지정한 순서대로 읽습니다. `--limit N`은 전체 파일에서 조건에 맞는 처음 N개 레코드를 선택합니다. 배열 인덱스로 값을 읽고, 출력할 필드를 선택하고, `group_by(.service) | count`로 서비스별 레코드 수를 집계할 수 있습니다. 기존 `prism-cli` 명령도 계속 사용할 수 있습니다.

## Lëtzebuergesch

`prism query` liest méi Logfichieren an der uginner Reiefolleg, och Fichieren am gzip- oder Zstandard-Format. `--limit N` wielt iwwer all Fichieren déi éischt N passend Datensätz aus. Mat enger Ufro kann een iwwer en Index op en Array-Element zougräifen, Ausgabefelder auswielen a mat `group_by(.service) | count` d'Datensätz pro Service zielen. De Kommando `prism-cli` bleift disponibel.

## Lietuvių

`prism query` nurodyta tvarka skaito kelis žurnalo failus, įskaitant suspaustus gzip arba Zstandard. `--limit N` iš visų failų atrenka pirmuosius N sąlygą atitinkančių įrašų. Užklausoje galima pasiekti masyvo elementą pagal indeksą, pasirinkti išvedamus laukus ir suskaičiuoti kiekvienos paslaugos įrašus naudojant `group_by(.service) | count`. Komanda `prism-cli` taip pat išlieka.

## Latviešu

`prism query` nolasa vairākus žurnālfailus norādītajā secībā, tostarp ar gzip vai Zstandard saspiestus failus. `--limit N` no visiem failiem kopā atlasa pirmos N atbilstošos ierakstus. Vaicājumā var piekļūt masīva elementam pēc indeksa, izvēlēties izvades laukus un ar `group_by(.service) | count` saskaitīt ierakstus katram pakalpojumam. Komanda `prism-cli` joprojām ir pieejama.

## Te reo Māori

Ka pānui a `prism query` i ngā kōnae rangitaki maha i te raupapa kua hoatu, tae atu ki ngā kōnae gzip me ngā kōnae Zstandard. Mā `--limit N` ka tīpakohia ngā tāurunga tuatahi e N e ōrite ana ki te paearu puta noa i ngā kōnae katoa. Ka taea te kōwhiri āpure hei whakaatu, te tiki tūemi mā te taupū, me te tatau i ngā tāurunga mō ia ratonga mā `group_by(.service) | count`. Kei te wātea tonu te tono `prism-cli`.

## Bahasa Melayu

`prism query` membaca beberapa fail log mengikut turutan yang diberikan, termasuk fail gzip dan Zstandard. `--limit N` memilih N rekod sepadan yang pertama daripada keseluruhan fail. Pertanyaan boleh mengakses unsur tatasusunan mengikut indeks, memilih medan keluaran dan mengira bilangan rekod bagi setiap perkhidmatan dengan `group_by(.service) | count`. Arahan `prism-cli` masih tersedia.

## Malti

`prism query` jaqra diversi fajls tar-reġistru fl-ordni mogħtija, inklużi fajls ikkompressati b’gzip jew Zstandard. `--limit N` jagħżel l-ewwel N rekords li jaqblu mill-fajls kollha flimkien. Tista’ taċċessa element ta’ array permezz tal-indiċi, tagħżel l-oqsma għall-output u tgħodd ir-rekords għal kull servizz b’`group_by(.service) | count`. Il-kmand `prism-cli` għadu disponibbli.

## Norsk bokmål

`prism query` leser flere loggfiler i den angitte rekkefølgen, også gzip- og Zstandard-filer. `--limit N` velger de første N treffene på tvers av alle filene. Du kan hente et element med en indeks, velge hvilke felt som skal vises, og telle poster per tjeneste med `group_by(.service) | count`. Kommandoen `prism-cli` er fortsatt tilgjengelig.

## Nederlands

`prism query` leest meerdere logbestanden in de opgegeven volgorde, ook als ze met gzip of Zstandard zijn gecomprimeerd. `--limit N` selecteert de eerste N overeenkomende records uit alle bestanden samen. Een query kan array-elementen op index opvragen, uitvoervelden kiezen en met `group_by(.service) | count` records per dienst tellen. De opdracht `prism-cli` blijft beschikbaar.

## Norsk nynorsk

`prism query` les fleire loggfiler i den rekkjefølgja du oppgjev, òg gzip- og Zstandard-filer. `--limit N` vel dei første N treffa på tvers av alle filene. Du kan hente eit element med ein indeks, velje kva felt som skal visast, og telje postar per teneste med `group_by(.service) | count`. Kommandoen `prism-cli` er framleis tilgjengeleg.

## Português

`prism query` lê vários ficheiros de registo pela ordem indicada, incluindo ficheiros comprimidos com gzip ou Zstandard. `--limit N` seleciona os primeiros N registos correspondentes no conjunto dos ficheiros. As consultas permitem aceder a elementos de uma matriz pelo índice, escolher os campos de saída e contar registos por serviço com `group_by(.service) | count`. O comando `prism-cli` continua disponível.

## Rumantsch

`prism query` legia pliras datotecas da protocol en l’urden inditgà, era datotecas cumprimidas cun gzip u Zstandard. `--limit N` tscherna las emprimas N endataziuns che correspundan a la cundiziun en tut las datotecas ensemen. Ina dumonda po acceder ad in element d’in array cun ses index, tscherner ils champs per la sortida e dumbrar las endataziuns per servetsch cun `group_by(.service) | count`. Il cumond `prism-cli` resta disponibel.

## Slovenčina

`prism query` číta viacero súborov denníka v určenom poradí vrátane súborov gzip a Zstandard. Prepínač `--limit N` vyberie prvých N vyhovujúcich záznamov zo všetkých súborov spolu. V dopyte môžete pristupovať k prvkom poľa cez index, vybrať výstupné položky a pomocou `group_by(.service) | count` spočítať záznamy pre každú službu. Príkaz `prism-cli` zostáva k dispozícii.

## Slovenščina

`prism query` bere več dnevniških datotek v navedenem vrstnem redu, tudi datoteke, stisnjene z gzip ali Zstandard. Možnost `--limit N` izbere prvih N ustreznih zapisov iz vseh datotek skupaj. V poizvedbi lahko do elementa tabele dostopate z indeksom, izberete izhodna polja in z izrazom `group_by(.service) | count` preštejete zapise po storitvah. Ukaz `prism-cli` ostaja na voljo.

## Svenska

`prism query` läser flera loggfiler i den angivna ordningen, även filer som komprimerats med gzip eller Zstandard. `--limit N` väljer de första N träffarna sammanlagt i filerna. Du kan slå upp element med index, välja vilka fält som ska visas och räkna poster per tjänst med `group_by(.service) | count`. Kommandot `prism-cli` finns kvar.

## தமிழ்

`prism query` பல பதிவுக் கோப்புகளை நீங்கள் கொடுத்த வரிசையில் படிக்கும். gzip அல்லது Zstandard மூலம் சுருக்கப்பட்ட கோப்புகளையும் படிக்கலாம். எல்லாக் கோப்புகளிலும் நிபந்தனைக்குப் பொருந்தும் முதல் N பதிவுகளை `--limit N` தேர்ந்தெடுக்கும். வரிசைக்குறியீட்டைப் பயன்படுத்தி மதிப்பைப் பெறலாம், வெளியீட்டுப் புலங்களைத் தேர்ந்தெடுக்கலாம், `group_by(.service) | count` மூலம் ஒவ்வொரு சேவைக்குமான பதிவுகளை எண்ணலாம். `prism-cli` கட்டளையையும் தொடர்ந்து பயன்படுத்தலாம்.

## Türkçe

`prism query`, gzip veya Zstandard ile sıkıştırılanlar dâhil birden fazla günlük dosyasını verilen sırayla okur. `--limit N`, tüm dosyalarda koşula uyan ilk N kaydı seçer. Sorgularda dizi elemanlarına indeksle erişebilir, çıktı alanlarını seçebilir ve `group_by(.service) | count` ile her hizmetin kayıtlarını sayabilirsiniz. `prism-cli` komutu da kullanılabilir.

## اردو

`prism query` متعدد لاگ فائلوں کو دی گئی ترتیب سے پڑھتا ہے، جن میں gzip یا Zstandard سے سکیڑی گئی فائلیں بھی شامل ہیں۔ `--limit N` تمام فائلوں میں سے شرط پر پورا اترنے والے پہلے N ریکارڈ منتخب کرتا ہے۔ استفسار میں اشاریے کے ذریعے ارے کا عنصر حاصل کیا جا سکتا ہے، آؤٹ پٹ کے خانے چنے جا سکتے ہیں اور `group_by(.service) | count` کے ذریعے ہر سروس کے ریکارڈ گنے جا سکتے ہیں۔ `prism-cli` کمانڈ بھی دستیاب ہے۔
