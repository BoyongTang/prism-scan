# prism-scan v0.1.0

Download the archive for your platform and verify its SHA-256 against the attached `SHA256SUMS`. Run `prism-cli --lang en --help` to get started. The guides include installation and query examples for all 41 written locales.

[Languages / 全部语言](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/README.md) · [Benchmark report / 基准报告](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/bench-v0.1.0.md) · [SHA256SUMS](https://github.com/BoyongTang/prism-scan/releases/download/v0.1.0/SHA256SUMS)

## English

v0.1.0 adds a double-buffered WGSL compute backend for Vulkan on Linux and Windows. Apple Silicon can use native zero-copy Metal or the same WGSL shader through wgpu-Metal. Auto falls back to CPU SIMD when only a software adapter is available. Scan and query accept mapped files and stdin. [Scan and query](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/en.md)

## 简体中文

v0.1.0 新增双缓冲 WGSL 计算后端，Linux 和 Windows 可通过 Vulkan 运行。在 Apple Silicon 上可选原生零拷贝 Metal，也可通过 wgpu-Metal 运行同一份 WGSL。auto 在仅有软件适配器时使用 CPU SIMD。scan 和 query 均支持文件或标准输入。 [扫描与查询](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/zh-Hans.md)

## 繁體中文

v0.1.0 新增雙緩衝 WGSL 運算後端，可在 Linux 和 Windows 上透過 Vulkan 執行。Apple Silicon 可使用原生零拷貝 Metal，或透過 wgpu-Metal 執行同一份著色器。只有軟體轉譯器時，自動模式會選用 CPU SIMD。掃描與查詢皆可讀取記憶體映射檔案或標準輸入。 [掃描與查詢](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/zh-Hant.md)

## العربية

يستخدم محرّك WGSL في الإصدار v0.1.0 مخزنين مؤقتين لتحميل دفعة بينما تعالج وحدة الرسوميات الدفعة السابقة. يعمل هذا المحرّك عبر Vulkan على Linux وWindows، ويتوفر أيضًا محرّك Metal أصلي على macOS. إذا كان المحوّل الوحيد المتاح برمجيًا ويعمل على وحدة المعالجة المركزية، يختار الوضع `auto` مسار SIMD. يمكن القراءة من ملف أو من المدخل القياسي (stdin). [المسح والاستعلام](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/ar.md)

## Български

Версия v0.1.0 добавя обработка на GPU с WGSL и два редуващи се буфера за пренос. В Linux и Windows този режим използва Vulkan, а в macOS е налична и собствена реализация за Metal. Ако е наличен само софтуерен Vulkan адаптер, `auto` избира SIMD на процесора. Входните данни могат да идват от файл или от стандартния вход. [Първи стъпки](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/bg.md)

## বাংলা

v0.1.0-এর WGSL ইঞ্জিনটি দুটি বাফার ব্যবহার করে। GPU একটি ব্যাচ প্রক্রিয়া করার সময় পরের ব্যাচটি ভরা যায়। Linux ও Windows-এ এটি Vulkan ব্যবহার করে। macOS-এ নেটিভ Metal ইঞ্জিনও রয়েছে। শুধু CPU-তে চলা সফটওয়্যার অ্যাডাপ্টার পাওয়া গেলে `auto` মোড SIMD বেছে নেয়। ফাইল বা স্ট্যান্ডার্ড ইনপুট (stdin) থেকে ডেটা পড়া যায়। [স্ক্যান ও কুয়েরি](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/bn.md)

## Català

La versió v0.1.0 incorpora un motor de GPU amb WGSL i dos búfers de transferència que s’alternen, a més dels motors de CPU i del suport natiu per a Metal a macOS. A Linux i Windows, aquest motor fa servir Vulkan. Si només hi ha un adaptador de Vulkan per programari, `auto` tria SIMD a la CPU. Les dades es poden llegir d’un fitxer o de l’entrada estàndard. [Primers passos](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/ca.md)

## Čeština

Verze v0.1.0 doplňuje výpočty na CPU a nativní Metal na macOS o GPU backend s WGSL a dvojicí střídavých přenosových bufferů. V Linuxu a Windows využívá Vulkan. Pokud je k dispozici pouze softwarový adaptér Vulkan, režim `auto` zvolí SIMD na CPU. Vstupem může být soubor i standardní vstup. [První kroky](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/cs.md)

## Dansk

Version 0.1.0 tilføjer en dobbeltbufferet WGSL-motor til Vulkan på Linux og Windows. Apple Silicon kan bruge den indbyggede Metal-motor uden kopiering. Hvis der kun findes en softwareadapter, vælger automatisk tilstand CPU-SIMD. Både scanning og forespørgsler kan læse fra filer eller standardinput. [Scanning og forespørgsler](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/da.md)

## Deutsch

v0.1.0 ergänzt die CPU-Pfade und das native Metal-Backend für macOS um ein GPU-Backend mit WGSL und zwei abwechselnd genutzten Übertragungspuffern. Unter Linux und Windows nutzt es Vulkan. Steht nur ein Software-Vulkan-Adapter zur Verfügung, wählt `auto` den SIMD-Pfad der CPU. Dateien und die Standardeingabe lassen sich direkt verarbeiten. [Erste Schritte](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/de.md)

## Ελληνικά

Η v0.1.0 προσθέτει, δίπλα στην επεξεργασία με CPU και στην εγγενή υποστήριξη Metal για macOS, μια υλοποίηση για GPU με WGSL και δύο εναλλασσόμενες ενδιάμεσες μνήμες μεταφοράς. Σε Linux και Windows χρησιμοποιεί Vulkan. Αν διατίθεται μόνο προσαρμογέας Vulkan που υλοποιείται σε λογισμικό, η λειτουργία `auto` επιλέγει SIMD στη CPU. Η είσοδος μπορεί να προέρχεται από αρχείο ή από την τυπική είσοδο. [Πρώτα βήματα](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/el.md)

## Español

El motor WGSL de v0.1.0 usa dos búferes para cargar un lote mientras la GPU procesa el anterior. Utiliza Vulkan en Linux y Windows. macOS también dispone de un motor Metal nativo. Si solo hay un adaptador de software que se ejecuta en la CPU, el modo `auto` elige SIMD. Se admiten archivos y entrada estándar (stdin). [Escaneo y consultas](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/es.md)

## Eesti

Versioon v0.1.0 lisab CPU-l töötavate lahenduste ja macOS-i Metal-toe kõrvale GPU-teostuse, mis kasutab WGSL-i ja kaht vaheldumisi täidetavat edastuspuhvrit. Linuxis ja Windowsis kasutatakse selleks Vulkanit. Kui saadaval on ainult tarkvaraline Vulkani adapter, valib `auto` CPU SIMD-käsud. Andmeid saab lugeda nii failist kui ka standardsisendist. [Esimesed sammud](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/et.md)

## Suomi

Versio 0.1.0 tuo Linuxin ja Windowsin Vulkan-laitteille kaksoispuskuroidun WGSL-taustajärjestelmän. Apple Silicon tukee myös natiivia Metal-toteutusta ilman kopiointia. Jos käytettävissä on vain ohjelmistopohjainen sovitin, automaattinen valinta käyttää suorittimen SIMD-käskyjä. Skannaus ja kyselyt voivat lukea tiedostoa tai vakiosyötettä. [Skannaus ja kyselyt](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/fi.md)

## Français

Le moteur WGSL de la version v0.1.0 utilise deux tampons pour charger un lot pendant que le GPU traite le précédent. Il s’appuie sur Vulkan sous Linux et Windows. Un moteur Metal natif est également disponible sous macOS. Si le seul adaptateur disponible est un adaptateur logiciel fonctionnant sur le CPU, le mode `auto` choisit SIMD. L’entrée peut provenir d’un fichier ou de l’entrée standard (stdin). [Analyse et requêtes](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/fr.md)

## Gaeilge

Cuireann v0.1.0 próiseáil GPU le WGSL agus dhá mhaolán aistrithe a úsáidtear ar a seal leis na roghanna CPU agus leis an tacaíocht dhúchasach do Metal ar macOS. Úsáidtear Vulkan ar Linux agus ar Windows. Mura bhfuil ach cuibheoir Vulkan bogearraí ar fáil, roghnaíonn `auto` SIMD ar an CPU. Glactar le sonraí ó chomhad nó ón ionchur caighdeánach. [Na chéad chéimeanna](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/ga.md)

## עברית

מנוע WGSL בגרסה v0.1.0 משתמש בשני חוצצים, כך שאפשר לטעון מקבץ נתונים אחד בזמן שהמעבד הגרפי מעבד את המקבץ הקודם. ב־Linux וב־Windows המנוע משתמש ב־Vulkan. ב־macOS זמין גם מנוע Metal מובנה. כאשר זמין רק מתאם תוכנה הפועל על המעבד המרכזי, מצב `auto` בוחר ב־SIMD. אפשר לקרוא קלט מקובץ או מהקלט התקני (stdin). [סריקה ושאילתות](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/he.md)

## हिन्दी

v0.1.0 का WGSL बैकएंड दो बफ़र इस्तेमाल करता है, ताकि एक बैच GPU पर चलते समय अगला बैच भरा जा सके। Linux और Windows पर यह Vulkan का इस्तेमाल करता है। macOS पर नेटिव Metal बैकएंड भी उपलब्ध है। अगर सिर्फ़ CPU पर चलने वाला सॉफ़्टवेयर अडैप्टर मिले, तो `auto` मोड SIMD चुनता है। इनपुट फ़ाइल या stdin से पढ़ा जा सकता है। [स्कैन और क्वेरी](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/hi.md)

## Hrvatski

Izdanje v0.1.0 uz obradu na CPU-u i izvorni Metal na macOS-u uvodi obradu na GPU-u s pomoću WGSL-a i dvaju naizmjeničnih prijenosnih spremnika. Na Linuxu i Windowsima upotrebljava Vulkan. Ako je dostupan samo softverski adapter za Vulkan, `auto` odabire SIMD na CPU-u. Podaci se mogu čitati iz datoteke ili sa standardnog ulaza. [Prvi koraci](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/hr.md)

## Bahasa Indonesia

Mesin WGSL pada v0.1.0 menggunakan dua buffer agar satu batch dapat diisi selagi GPU memproses batch sebelumnya. Mesin ini menggunakan Vulkan di Linux dan Windows. macOS juga memiliki mesin Metal bawaan. Jika yang tersedia hanya adaptor perangkat lunak yang berjalan di CPU, mode `auto` memilih SIMD. Masukan dapat berasal dari berkas atau stdin. [Pemindaian dan kueri](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/id.md)

## Íslenska

Útgáfa 0.1.0 bætir við WGSL-reiknivél með tvöföldum biðminnum fyrir Vulkan á Linux og Windows. Apple Silicon styður innbyggða Metal-vinnslu án afritunar. Ef aðeins er tiltækur hugbúnaðarrekill velur sjálfvirka stillingin SIMD á aðalörgjörvanum. Skönnun og fyrirspurnir geta lesið úr skrám og af staðalinntaki. [Skönnun og fyrirspurnir](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/is.md)

## Italiano

La versione v0.1.0 affianca ai percorsi CPU e a Metal nativo su macOS un backend GPU che usa WGSL e due buffer di trasferimento alternati. Su Linux e Windows questo backend usa Vulkan. Se è disponibile solo un adattatore Vulkan software, `auto` seleziona SIMD sulla CPU. L’ingresso può essere un file o lo standard input. [Primi passi](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/it.md)

## 日本語

v0.1.0 では、CPU と macOS のネイティブ Metal に加え、WGSL シェーダーと転送用のダブルバッファを使う GPU バックエンドが利用できます。Linux と Windows では Vulkan を使用します。ソフトウェアの Vulkan アダプターしかない環境では、`auto` は CPU の SIMD を選択します。ファイルと標準入力の両方に対応しています。 [使い方](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/ja.md)

## 한국어

v0.1.0의 WGSL 엔진은 버퍼 두 개를 사용해 GPU가 한 배치를 처리하는 동안 다음 배치를 채웁니다. Linux와 Windows에서는 Vulkan을 사용하며, macOS에서는 네이티브 Metal 엔진도 사용할 수 있습니다. CPU에서 실행되는 소프트웨어 어댑터만 있으면 `auto` 모드는 SIMD를 선택합니다. 파일과 표준 입력(stdin)을 모두 지원합니다. [스캔과 쿼리](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/ko.md)

## Lëtzebuergesch

Nieft der Veraarbechtung op der CPU an der nativer Ënnerstëtzung fir Metal op macOS bitt v0.1.0 eng GPU-Implementatioun mat WGSL an zwee Transfertpufferen, déi sech ofwiesselen. Op Linux a Windows benotzt se Vulkan. Wann nëmmen e softwarebaséierte Vulkan-Adapter disponibel ass, wielt `auto` de SIMD-Modus vun der CPU. D’Date kënnen aus engem Fichier oder vun der Standardagab kommen. [Éischt Schrëtt](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/lb.md)

## Lietuvių

Versijoje v0.1.0 greta skaičiavimų procesoriuje ir savosios „Metal“ realizacijos „macOS“ sistemai atsirado GPU realizacija su WGSL ir dviem pakaitomis naudojamais duomenų perdavimo buferiais. „Linux“ ir „Windows“ sistemose ji naudoja „Vulkan“. Jei prieinamas tik programinis „Vulkan“ adapteris, režimas `auto` parenka procesoriaus SIMD instrukcijas. Duomenys gali būti skaitomi iš failo arba standartinės įvesties. [Pirmieji žingsniai](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/lt.md)

## Latviešu

Versija v0.1.0 papildina apstrādi ar CPU un macOS iebūvēto Metal atbalstu ar GPU aprēķiniem, kuros izmanto WGSL un divus pārmaiņus lietotus pārsūtīšanas buferus. Linux un Windows sistēmās šī realizācija izmanto Vulkan. Ja pieejams tikai programmatūras Vulkan adapteris, `auto` izvēlas CPU SIMD instrukcijas. Datus var lasīt no faila vai standarta ievades. [Pirmie soļi](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/lv.md)

## Te reo Māori

E rua ngā pūreirei o te pūkaha WGSL i te putanga v0.1.0. Ka taea te uta i tētahi huinga raraunga i te wā e tukatuka ana te GPU i te huinga o mua. Ka whakamahia te Vulkan i Linux me Windows. He pūkaha Metal taketake hoki kei macOS. Mēnā ko te pūurutau pūmanawa e rere ana i te CPU anake te mea e wātea ana, ka kōwhiri te aratau `auto` i te SIMD. Ka taea te pānui mai i tētahi kōnae, mai rānei i te tāuru paerewa (stdin). [Te matawai me te uiui](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/mi.md)

## Bahasa Melayu

Enjin WGSL dalam v0.1.0 menggunakan dua penimbal supaya kelompok data seterusnya boleh dimuatkan semasa GPU memproses kelompok sebelumnya. Enjin ini menggunakan Vulkan pada Linux dan Windows. macOS turut menyediakan enjin Metal asli. Jika hanya penyesuai perisian yang berjalan pada CPU tersedia, mod `auto` memilih SIMD. Input boleh dibaca daripada fail atau input piawai (stdin). [Imbasan dan pertanyaan](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/ms.md)

## Malti

Minbarra l-ipproċessar fuq is-CPU u l-appoġġ nattiv għal Metal fuq macOS, il-verżjoni v0.1.0 żżid l-ipproċessar fuq il-GPU b’WGSL u żewġ buffers li jalternaw fit-trasferiment tad-data. Fuq Linux u Windows din l-implimentazzjoni tuża Vulkan. Jekk ikun hemm biss adapter Vulkan ibbażat fuq is-software, `auto` jagħżel SIMD fuq is-CPU. Id-data tista’ tinqara minn fajl jew mill-input standard. [L-ewwel passi](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/mt.md)

## Norsk bokmål

Versjon 0.1.0 innfører en dobbeltbufret WGSL-motor for Vulkan på Linux og Windows. Apple Silicon kan bruke innebygd Metal uten kopiering. Med bare et programvarebasert grafikkort velger automatisk modus SIMD på CPU-en. Både skanning og spørringer kan lese fra filer eller standard inndata. [Skanning og spørringer](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/nb.md)

## Nederlands

Versie 0.1.0 voegt een dubbel gebufferde WGSL-backend toe voor Vulkan op Linux en Windows. Apple Silicon ondersteunt native zero-copy Metal. Als alleen een softwareadapter beschikbaar is, kiest de automatische modus CPU-SIMD. Scannen en zoeken werken met bestanden en standaardinvoer. [Scannen en zoeken](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/nl.md)

## Norsk nynorsk

Versjon 0.1.0 legg til ein dobbeltbufra WGSL-motor for Vulkan på Linux og Windows. Apple Silicon kan nytte innebygd Metal utan kopiering. Dersom berre ein programvarebasert grafikkadapter er tilgjengeleg, vel automatisk modus SIMD på CPU-en. Både skanning og spørjingar kan lese frå filer eller standard innstraum. [Skanning og spørjingar](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/nn.md)

## Português

O motor WGSL da versão v0.1.0 usa dois buffers para carregar um lote enquanto a GPU processa o anterior. Usa Vulkan em Linux e Windows. Em macOS também está disponível um motor Metal nativo. Quando o único adaptador é implementado por software e corre na CPU, o modo `auto` seleciona SIMD. Os dados podem ser lidos a partir de um ficheiro ou da entrada padrão (stdin). [Leitura e consultas](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/pt.md)

## Rumantsch

La versiun v0.1.0 agiunta a las opziuns per la CPU ed al sustegn nativ per Metal sin macOS in’implementaziun per la GPU cun WGSL e dus buffers che vegnan duvrads alternantamain per transferir datas. Sin Linux e Windows utilisescha ella Vulkan. Sch’i dat mo in adattatur Vulkan realisà cun software, tscherna `auto` SIMD sin la CPU. Las datas pon vegnir legidas d’ina datoteca u da l’entrada da standard. [Emprims pass](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/rm.md)

## Slovenčina

Verzia v0.1.0 dopĺňa spracovanie na CPU a natívny Metal na macOS o výpočty na GPU s WGSL a dvojicou striedajúcich sa prenosových vyrovnávacích pamätí. V Linuxe a vo Windows tento režim používa Vulkan. Ak je k dispozícii iba softvérový adaptér Vulkan, `auto` vyberie SIMD na CPU. Dáta možno čítať zo súboru aj zo štandardného vstupu. [Prvé kroky](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/sk.md)

## Slovenščina

Različica v0.1.0 poleg izvedb za CPU in izvorne podpore za Metal v macOS prinaša obdelavo na GPU z WGSL in dvema izmeničnima prenosnima medpomnilnikoma. V Linuxu in Windows uporablja Vulkan. Kadar je na voljo samo programski vmesnik Vulkan brez strojnega pospeševanja, način `auto` izbere SIMD na CPU. Vhodne podatke lahko bere iz datoteke ali s standardnega vhoda. [Prvi koraki](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/sl.md)

## Svenska

Version 0.1.0 tillför en dubbelbuffrad WGSL-motor för Vulkan på Linux och Windows. Apple Silicon kan använda inbyggd Metal utan kopiering. I automatiskt läge väljs CPU-SIMD om bara ett programvarubaserat grafikkort är tillgängligt. Både skanning och frågor kan läsa filer eller standardindata. [Skanning och frågor](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/sv.md)

## தமிழ்

v0.1.0 பதிப்பின் WGSL இயந்திரம் இரண்டு இடையகங்களைப் பயன்படுத்துகிறது. GPU ஒரு தரவுத் தொகுதியைச் செயலாக்கும்போதே அடுத்த தொகுதியை ஏற்ற முடியும். Linux மற்றும் Windows தளங்களில் இது Vulkan வழியாக இயங்குகிறது. macOS-இல் நேரடியாக Metal பயன்படுத்தும் இயந்திரமும் உள்ளது. CPU-இல் இயங்கும் மென்பொருள் அடாப்டர் மட்டுமே கிடைத்தால் `auto` முறை SIMD-ஐத் தேர்ந்தெடுக்கும். ஒரு கோப்பிலிருந்தோ நிலையான உள்ளீட்டிலிருந்தோ (stdin) தரவைப் படிக்கலாம். [ஸ்கேன் மற்றும் வினவல்](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/ta.md)

## Türkçe

v0.1.0 sürümündeki WGSL motoru çift tampon kullanır. GPU bir veri grubunu işlerken sonraki grup yüklenebilir. Bu motor Linux ve Windows'ta Vulkan kullanır. macOS'ta ayrıca yerel Metal motoru bulunur. Yalnızca CPU üzerinde çalışan bir yazılım bağdaştırıcısı varsa `auto` modu SIMD yolunu seçer. Girdi bir dosyadan veya standart girdiden (stdin) okunabilir. [Tarama ve sorgulama](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/tr.md)

## اردو

v0.1.0 کا WGSL انجن دو بفر استعمال کرتا ہے تاکہ GPU کے ایک بیچ پر کام کے دوران اگلا بیچ بھرا جا سکے۔ یہ Linux اور Windows پر Vulkan استعمال کرتا ہے۔ macOS کے لیے نیٹو Metal انجن بھی دستیاب ہے۔ اگر صرف CPU پر چلنے والا سافٹ ویئر اڈاپٹر ملے تو `auto` موڈ SIMD منتخب کرتا ہے۔ ان پٹ فائل یا stdin سے پڑھی جا سکتی ہے۔ [اسکین اور استفسار](https://github.com/BoyongTang/prism-scan/blob/v0.1.0/docs/i18n/ur.md)
