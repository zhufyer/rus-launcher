# Rus Cosmetics: your own skin, cape and card

[English](#english) · [فارسی](#فارسی)

<p align="center"><img src="cosmetics.jpg" alt="Settings › Cosmetics › My own" width="100%"></p>

## English

Rus Cosmetics shows every Rus Launcher player's look to every other Rus Launcher player on the
same Minecraft server. Nothing is installed on the server, there is no server of ours, and players
without Rus Launcher see the game as usual.

There are two kinds of look:

- **From the Rus pack**: a skin, an HD cape, a card style and a frame colour, picked under
  Settings › Cosmetics. The pictures ship inside the launcher, so only a few numbers travel between
  players (on the cape bit of the skin-parts byte every server already forwards). No network at all.
- **My own**: your own skin, cape and card picture, under Settings › Cosmetics › My own. Drop a file
  on a slot or type its path and press Use. Your own picture wins over the pack one.

### Network only when another Rus player is on your server

Your own pictures are too big for the cape bit, so they travel peer to peer through the BitTorrent
Mainline DHT (BEP 44). The rule is simple: **the network is used only when it is needed.**

1. You join a multiplayer server.
2. The game's agent hears at least one other Rus player there (the cape-bit beacon, which never
   leaves the server).
3. Only then the agent writes a small file in the launcher's data folder (`session/active.json`, with a
   hash of the server address, your share id and the ids it heard, refreshed every 10 s).
4. The launcher, which until then only reads that local file (every 2 s), starts its DHT node from one
   background thread. It publishes your own look (with *Share my own look* on) and fetches the other
   players' looks **by their exact key**. It never scans or crawls, and it does not answer anyone
   else's DHT requests.
5. When you leave the server, or no other Rus player has been there for 5 minutes, the file goes away
   and the launcher stops the node.

In menus, in singleplayer and on a server with no other Rus player, nothing goes online. A look you
already fetched is kept in `cosmetics/cache/` (up to 50 MB, oldest first out) and used again with no
network.

The game itself never touches the network: the agent only reads and writes files on a background
thread and turns a picture into a texture on the render thread, at most one per tick. If the launcher
is closed or the DHT is blocked (a firewall, no internet), the game plays exactly the same and players
keep their pack look.

### What you can share

| Slot | Takes | Shared as |
|---|---|---|
| Skin | a 64×64 PNG (an old 64×32 skin is converted), wide or slim arms | PNG |
| Cape | a PNG twice as wide as tall: 64×32, 128×64, 256×128 or 512×256 | PNG |
| Card | any PNG or JPEG, cut to 2:1 from its centre | 300×150 JPEG, at most 16 KB |

Every picture is re-encoded before it is shared, and again after it is fetched, so only pixels pass.
Your share id is the hash of your look: change a picture and the id changes with it.

### Switches

- **Share my own look**: others on the same server see your own pictures. Off: your own look shows
  only to you, and nothing is published.
- **Show others' custom cosmetics**: see the own looks other players share. Off: they keep their
  pack look for you and nothing is fetched.

The status line under the switches says what the network is doing right now.

### Versions and loaders

- **Versions**: name tables for all 68 releases from 1.8.9 to 26.4.1 (1.8.9-1.21.11 and 26.1 to 26.4.1).
- **Loaders**: Vanilla, Fabric, Quilt, Forge and NeoForge. The launcher tells the agent which loader the
  instance runs (`loader=`), and the agent checks which names the game really uses (official, Fabric's
  intermediary, Forge's SRG or Mojang's).
- **Checked in a real game**: 26.4.1 and 1.21.4 on Vanilla. Other versions pass the table check against
  their client jars but have not been played; Fabric, Quilt, Forge and NeoForge are experimental.
- **Safe by design**: if anything in the agent fails, cosmetics turn off for that game and the game goes on.
- What shows depends on the version: the icon, the pack skin and cape everywhere; the nametag card from
  1.21.2; the tab card grid on 1.21.9 and later and 26.x (older versions keep the vanilla tab with the icon).

### Limits

- The first time two Rus players meet, the share id takes about 3 minutes to cross the beacon
  (it re-announces every 30 s), and the DHT fetch a few seconds more. A look already in the cache shows
  as soon as the share id arrives.
- The custom card shows in the tab grid (1.21.9 and later, 26.x). The nametag over the head keeps the
  built-in card style of the pack.
- Both players need the launcher open while they play for the DHT part (the beacon and the pack look
  work without it).
- The Rus beacon only works between players close enough to see each other (entity tracking range).
- Choose a new picture while the game runs and it shows from the next game you start.

## فارسی

<div dir="rtl">

Rus Cosmetics ظاهر هر بازیکن Rus Launcher را به بقیه‌ی بازیکنان Rus Launcher در همان سرور ماینکرفت
نشان می‌دهد. روی سرور هیچ چیزی نصب نمی‌شود، هیچ سروری از ما در کار نیست و بازیکنانی که Rus Launcher
ندارند بازی را مثل همیشه می‌بینند.

دو نوع ظاهر داریم:

- **از پک Rus**: اسکین، کیپ HD، سبک کارت و رنگ قاب، در تنظیمات › Cosmetics. تصویرها داخل خود لانچر
  هستند و فقط چند عدد بین بازیکنان جابه‌جا می‌شود (روی بیت کیپ). بدون هیچ اینترنتی.
- **مال خودم (My own)**: اسکین، کیپ و عکس کارت خودت، در تنظیمات › Cosmetics › My own. فایل را روی
  خانه‌اش بکش و رها کن یا مسیرش را بنویس و Use را بزن. تصویر خودت جای تصویر پک را می‌گیرد.

### اینترنت فقط وقتی یک بازیکن Rus دیگر در سرورت باشد

تصویرهای خودت برای بیت کیپ بزرگ‌اند، پس به‌صورت نظیربه‌نظیر از طریق DHT بیت‌تورنت (BEP 44) جابه‌جا
می‌شوند. قانون ساده است: **اینترنت فقط وقتی لازم است استفاده می‌شود.**

۱. وارد یک سرور چندنفره می‌شوی.
۲. ایجنت داخل بازی دست‌کم یک بازیکن Rus دیگر را آنجا می‌شنود (بیکن بیت کیپ که از خود سرور بیرون نمی‌رود).
۳. فقط آن موقع ایجنت یک فایل کوچک در پوشه‌ی داده‌ی لانچر می‌نویسد (`session/active.json` با هش آدرس
   سرور، شناسه‌ی اشتراک تو و شناسه‌هایی که شنیده، هر ۱۰ ثانیه تازه می‌شود).
۴. لانچر که فقط همین فایل محلی را می‌خواند، گره‌ی DHT را از یک رشته‌ی پس‌زمینه روشن
   می‌کند، ظاهر تو را منتشر می‌کند (اگر «Share my own look» روشن باشد) و ظاهر بقیه را **فقط با کلید
   دقیقشان** می‌گیرد. هیچ‌وقت جست‌وجو یا خزش نمی‌کند و به درخواست‌های DHT دیگران جواب نمی‌دهد.
۵. وقتی از سرور بیرون می‌آیی، یا ۵ دقیقه هیچ بازیکن Rus دیگری آنجا نباشد، فایل پاک می‌شود و لانچر
   گره را خاموش می‌کند.

در منوها، در تک‌نفره و در سروری که بازیکن Rus دیگری ندارد، هیچ چیزی آنلاین نمی‌شود. ظاهری که یک بار
گرفته شده در `cosmetics/cache/` می‌ماند (تا ۵۰ مگابایت، قدیمی‌ترها اول پاک می‌شوند) و دوباره بدون
اینترنت استفاده می‌شود.

خود بازی هیچ‌وقت به اینترنت دست نمی‌زند: ایجنت فقط روی یک رشته‌ی پس‌زمینه فایل می‌خواند و می‌نویسد و در
هر تیک حداکثر یک تصویر را به تکسچر تبدیل می‌کند. اگر لانچر بسته باشد یا DHT مسدود باشد، بازی دقیقاً
همان‌طور اجرا می‌شود و بازیکنان ظاهر پک خودشان را نگه می‌دارند.

### چه چیزی را می‌شود به اشتراک گذاشت

| خانه | ورودی | ارسال به شکل |
|---|---|---|
| اسکین | PNG با ابعاد ۶۴×۶۴ (اسکین قدیمی ۶۴×۳۲ تبدیل می‌شود)، دست پهن یا باریک | PNG |
| کیپ | PNG با عرض دو برابر ارتفاع: ۶۴×۳۲ تا ۵۱۲×۲۵۶ | PNG |
| کارت | هر PNG یا JPEG، از وسط به نسبت ۲:۱ بریده می‌شود | JPEG با ابعاد ۳۰۰×۱۵۰، حداکثر ۱۶ کیلوبایت |

هر تصویر قبل از ارسال و دوباره بعد از دریافت از نو ساخته می‌شود تا فقط پیکسل‌ها عبور کنند.
شناسه‌ی اشتراک تو هش ظاهرت است: تصویر را عوض کنی، شناسه هم عوض می‌شود.

### کلیدها

- **Share my own look**: بقیه در همان سرور تصویرهای خودت را می‌بینند. خاموش: ظاهر خودت فقط برای
  خودت نشان داده می‌شود و چیزی منتشر نمی‌شود.
- **Show others' custom cosmetics**: ظاهر شخصی بقیه را ببین. خاموش: برای تو ظاهر پک‌شان را دارند و
  چیزی دریافت نمی‌شود.

خط وضعیت زیر کلیدها می‌گوید اینترنت همین الان چه می‌کند.

### نسخه‌ها و لودرها

- **نسخه‌ها**: جدول نام‌ها برای هر ۶۸ نسخه‌ی رسمی از 1.8.9 تا 26.4.1 (1.8.9 تا 1.21.11 و 26.1 تا 26.4.1).
- **لودرها**: Vanilla، Fabric، Quilt، Forge و NeoForge. لانچر به ایجنت می‌گوید اینستنس با کدام لودر اجرا
  می‌شود (`loader=`) و ایجنت خودش بررسی می‌کند بازی واقعاً با کدام نام‌ها اجرا شده است.
- **تست‌شده در بازی واقعی**: 26.4.1 و 1.21.4 روی Vanilla. بقیه‌ی نسخه‌ها از بررسی جدول در برابر فایل
  بازی‌شان رد شده‌اند ولی بازی نشده‌اند؛ Fabric، Quilt، Forge و NeoForge آزمایشی هستند.
- **بی‌خطر**: اگر هر بخشی از ایجنت خطا بدهد، کازمتیک‌ها برای همان بازی خاموش می‌شوند و بازی ادامه پیدا می‌کند.
- آنچه دیده می‌شود به نسخه بستگی دارد: آیکن، اسکین و کیپ پک در همه‌ی نسخه‌ها؛ کارت نیم‌تگ از 1.21.2؛
  جدول کارت Tab در 1.21.9 به بعد و 26.x (نسخه‌های قدیمی‌تر Tab معمولی با آیکن دارند).

### محدودیت‌ها

- اولین باری که دو بازیکن Rus همدیگر را می‌بینند، رسیدن شناسه‌ی اشتراک از روی بیکن حدود ۳ دقیقه طول
  می‌کشد و دریافت از DHT چند ثانیه‌ی دیگر. ظاهری که در کش هست به محض رسیدن شناسه نشان داده می‌شود.
- کارت شخصی در جدول Tab نشان داده می‌شود (1.21.9 به بعد و 26.x). نیم‌تگ بالای سر همان سبک کارت پک را
  نگه می‌دارد.
- برای بخش DHT باید لانچر هر دو بازیکن هنگام بازی باز باشد (بیکن و ظاهر پک بدون آن هم کار می‌کنند).
- بیکن فقط بین بازیکنانی کار می‌کند که آن‌قدر نزدیک‌اند که همدیگر را ببینند.
- اگر وسط بازی تصویر جدیدی انتخاب کنی، از بازی بعدی که اجرا کنی نشان داده می‌شود.

</div>
