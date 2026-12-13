/**
 * Words for the setup helper at hoffle.online/setup (English) and /tr/setup
 * (Turkish). Plain data only: all of it goes to a client component. Keep the
 * steps in line with docs/self-hosting.md and docs/help/kendi-sunucun.md.
 */

export type SetupLang = "en" | "tr";
export type SetupOs = "linux" | "pi" | "mac" | "windows" | "nas";
export type SetupReach = "lan" | "quick" | "tunnel" | "caddy";

export const SETUP_PATH: Record<SetupLang, string> = { en: "/setup", tr: "/tr/setup" };

export interface SetupCopy {
  meta: { title: string; description: string };
  tag: string;
  title: [string, string, string];
  lead: string;
  q1: { title: string; options: Record<SetupOs, { label: string; hint: string }> };
  q2: { title: string; options: Record<SetupReach, { label: string; hint: string }> };
  domain: { label: string; placeholder: string; help: string; invalid: string };
  q3: { title: string; label: string; hint: string };
  plan: { title: string; progress: string; reset: string; copy: string; copied: string; done: string };
  nas: { title: string; body: string; link: string };
  steps: {
    docker: { title: string; linux: string; pi: string; mac: string; windows: string; check: string };
    download: { title: string; body: string };
    cloudflareTunnel: { title: string; items: string[] };
    caddy: { title: string; items: string[] };
    relay: { title: string; items: string[] };
    env: { title: string; body: string; unix: string; windows: string; paste: string; token: string; turnId: string; turnToken: string };
    start: { title: string; body: string };
    claim: { title: string; logs: string; logsQuick: string; lan: string; quick: string; domain: string; code: string };
    invite: { title: string; body: string; lanNote: string; quickNote: string };
    voiceCheck: { title: string; body: string };
  };
  footer: { full: string; manual: string; stuck: string };
}

const en: SetupCopy = {
  meta: {
    title: "Set up your own Hoffle, step by step",
    description: "Answer three questions and get your own checklist for hosting Hoffle: the commands, a ready-made settings file, and how to put it online for friends.",
  },
  tag: "setup helper",
  title: ["Your own Hoffle, ", "step by step", "."],
  lead: "Answer three questions and get a checklist made for you: the exact commands with copy buttons and a ready-made settings file. Your ticks are saved in this browser, so you can come back later.",
  q1: {
    title: "1. Where will Hoffle run?",
    options: {
      linux: { label: "Linux PC, home server or VPS", hint: "Ubuntu, Debian, Fedora…" },
      pi: { label: "Raspberry Pi", hint: "Pi 4 or 5 with a 64-bit OS" },
      mac: { label: "Mac", hint: "Stays on while Hoffle runs" },
      windows: { label: "Windows PC", hint: "Stays on while Hoffle runs" },
      nas: { label: "Unraid, TrueNAS or Synology", hint: "One container from the app store" },
    },
  },
  q2: {
    title: "2. How will your friends get in?",
    options: {
      lan: { label: "Only on my home Wi-Fi", hint: "Chat works; voice needs https, so only on this computer" },
      quick: { label: "Try it tonight", hint: "Instant https address, no account, changes on restart" },
      tunnel: { label: "My own domain, no router changes", hint: "Cloudflare Tunnel: free account, permanent address" },
      caddy: { label: "My own domain, I can forward ports", hint: "Caddy on this machine, ports 80 and 443" },
    },
  },
  domain: {
    label: "Your address",
    placeholder: "chat.example.com",
    help: "The domain friends will type, without https://. A free DuckDNS name works for Caddy.",
    invalid: "That doesn't look like a domain yet, like chat.example.com.",
  },
  q3: {
    title: "3. Voice",
    label: "Make sure everyone can hear each other",
    hint: "Adds Cloudflare's free relay (1,000 GB a month) so friends on mobile data or strict Wi-Fi can be heard. Recommended once friends join from outside.",
  },
  plan: { title: "Your checklist", progress: "{done} of {total} done", reset: "Start over", copy: "Copy", copied: "Copied", done: "Done" },
  nas: {
    title: "Use the single-container install",
    body: "Unraid, TrueNAS and Synology run Hoffle as one container from their app store or Docker page, without docker compose. The full guide has the exact settings.",
    link: "Single-container install →",
  },
  steps: {
    docker: {
      title: "Install Docker",
      linux: "Paste these in a terminal, then log out and back in (or reboot) so docker works without sudo.",
      pi: "Use Raspberry Pi OS 64-bit (Bookworm or newer). Paste these in a terminal, then log out and back in.",
      mac: "Install Docker Desktop from docker.com and open it. Leave it running: when it's closed, Hoffle stops too.",
      windows: "Install Docker Desktop from docker.com and Git for Windows from git-scm.com, open Docker Desktop and leave it running. Use PowerShell for the commands below.",
      check: "Both of these should print a version:",
    },
    download: { title: "Download Hoffle", body: "This makes a folder called hoffle. Every command from here on runs inside it." },
    cloudflareTunnel: {
      title: "Make your Cloudflare Tunnel",
      items: [
        "Make a free account at dash.cloudflare.com and add your domain (or buy one there).",
        "Open Zero Trust → Networks → Tunnels → Create a tunnel, pick Cloudflared, name it hoffle.",
        "On the install page choose Docker. Don't run its command: copy the long token after --token.",
        "Under Public hostnames add {domain}: service type HTTP, URL hoffle:8730. Save.",
      ],
    },
    caddy: {
      title: "Point your domain here and open two ports",
      items: [
        "Make {domain} point at this network's public IP (the one ifconfig.me shows). A free name from duckdns.org works.",
        "On your router, forward ports 80 and 443 (TCP) to this computer. A VPS already has them open.",
        "Caddy fetches the HTTPS certificate by itself on the first start; DNS changes can take up to an hour to arrive.",
      ],
    },
    relay: {
      title: "Get your free voice relay",
      items: [
        "In dash.cloudflare.com open Realtime → TURN Server and press Create (any name).",
        "Keep the page open: the next step asks for its Turn Token ID and API Token.",
      ],
    },
    env: {
      title: "Write your settings file",
      body: "Hoffle reads its settings from a file called .env in the hoffle folder. Open it with the command below, paste this in, and fill in the parts in CAPITALS.",
      unix: "Save with Ctrl+O and Enter, close with Ctrl+X.",
      windows: "Notepad asks to create the file: say Yes, paste, save, close.",
      paste: "Paste this:",
      token: "PASTE_YOUR_TUNNEL_TOKEN",
      turnId: "PASTE_THE_TURN_TOKEN_ID",
      turnToken: "PASTE_THE_API_TOKEN",
    },
    start: { title: "Start Hoffle", body: "The first start downloads about 1 GB and takes a couple of minutes. Later starts take seconds." },
    claim: {
      title: "Open it and claim it",
      logs: "This shows the setup code:",
      logsQuick: "This shows the setup code and your address:",
      lan: "Open http://localhost:8730 on this computer (from other devices at home: http://THIS-COMPUTER'S-IP:8730).",
      quick: "Your address is in the box that says “Your Hoffle is online for friends at”. It appears about ten seconds after the start; run the command again if it isn't there yet.",
      domain: "Open https://{domain}.",
      code: "Choose Claim this Hoffle, pick a username and password, and enter the setup code. That first account owns the place, and you land on a Finish setting up page that can get you an address, save the voice relay keys and join the Hoffle network with buttons.",
    },
    invite: {
      title: "Invite your friends",
      body: "You start with a server called The Hangout. Open Server Settings → Invites, press Create Invite Code and send your friends the link.",
      lanNote: "Over plain http, browsers only allow the microphone on this computer itself, so friends on other devices can chat but not talk. When you want voice, come back and pick a way to get in from outside.",
      quickNote: "Remember: the quick-tunnel address changes whenever the tunnel restarts. When you want one that stays, come back and pick “My own domain”.",
    },
    voiceCheck: {
      title: "Check voice",
      body: "Open Hoffle, press F12 (Console tab) and join a voice room. If there is no “no TURN relay” warning, the relay is in use.",
    },
  },
  footer: {
    full: "Full self-hosting guide",
    manual: "Hosting chapter in the manual",
    stuck: "Stuck? The full guide has a troubleshooting section, and you can ask in the Hoffle community.",
  },
};

const tr: SetupCopy = {
  meta: {
    title: "Kendi Hoffle'ını adım adım kur",
    description: "Üç soruyu yanıtla, Hoffle'ı kurman için sana özel bir liste çıksın: komutlar, hazır ayar dosyası ve arkadaşların için internete açma.",
  },
  tag: "kurulum yardımcısı",
  title: ["Kendi Hoffle'ın, ", "adım adım", "."],
  lead: "Üç soruyu yanıtla, sana özel bir liste çıksın: kopyala düğmeli komutlar ve hazır bir ayar dosyası. İşaretlediğin adımlar bu tarayıcıda saklanır, sonra kaldığın yerden devam edebilirsin.",
  q1: {
    title: "1. Hoffle nerede çalışacak?",
    options: {
      linux: { label: "Linux bilgisayar, ev sunucusu ya da VPS", hint: "Ubuntu, Debian, Fedora…" },
      pi: { label: "Raspberry Pi", hint: "64 bit işletim sistemli Pi 4 ya da 5" },
      mac: { label: "Mac", hint: "Hoffle çalıştıkça açık kalmalı" },
      windows: { label: "Windows bilgisayar", hint: "Hoffle çalıştıkça açık kalmalı" },
      nas: { label: "Unraid, TrueNAS ya da Synology", hint: "Uygulama mağazasından tek konteyner" },
    },
  },
  q2: {
    title: "2. Arkadaşların nasıl girecek?",
    options: {
      lan: { label: "Sadece evdeki Wi-Fi'dan", hint: "Sohbet çalışır; ses https ister, sadece bu bilgisayarda" },
      quick: { label: "Bu akşam bir deneyelim", hint: "Anında https adres, hesap yok, yeniden başlayınca değişir" },
      tunnel: { label: "Kendi alan adım, modeme dokunmadan", hint: "Cloudflare Tunnel: ücretsiz hesap, kalıcı adres" },
      caddy: { label: "Kendi alan adım, port yönlendirebilirim", hint: "Bu bilgisayarda Caddy, 80 ve 443 portları" },
    },
  },
  domain: {
    label: "Adresin",
    placeholder: "chat.ornek.com",
    help: "Arkadaşlarının yazacağı alan adı, https:// olmadan. Caddy için ücretsiz bir DuckDNS adı da olur.",
    invalid: "Bu henüz bir alan adına benzemiyor, chat.ornek.com gibi olmalı.",
  },
  q3: {
    title: "3. Ses",
    label: "Herkes birbirini duyabilsin",
    hint: "Cloudflare'in ücretsiz aktarıcısını ekler (ayda 1000 GB), böylece mobil veride ya da katı Wi-Fi'da olan arkadaşların da duyulur. Arkadaşlar dışarıdan bağlanacaksa önerilir.",
  },
  plan: { title: "Senin listen", progress: "{total} adımdan {done} tanesi tamam", reset: "Baştan başla", copy: "Kopyala", copied: "Kopyalandı", done: "Tamam" },
  nas: {
    title: "Tek konteyner kurulumunu kullan",
    body: "Unraid, TrueNAS ve Synology, Hoffle'ı docker compose olmadan, uygulama mağazasından ya da Docker sayfasından tek konteyner olarak çalıştırır. Tam ayarlar İngilizce rehberde.",
    link: "Tek konteyner kurulumu →",
  },
  steps: {
    docker: {
      title: "Docker'ı kur",
      linux: "Bunları terminale yapıştır, sonra docker'ın sudo'suz çalışması için oturumu kapatıp yeniden aç (ya da yeniden başlat).",
      pi: "Raspberry Pi OS 64 bit (Bookworm ya da daha yenisi) kullan. Bunları terminale yapıştır, sonra oturumu kapatıp yeniden aç.",
      mac: "docker.com'dan Docker Desktop'ı kur ve aç. Açık bırak: kapalıyken Hoffle da durur.",
      windows: "docker.com'dan Docker Desktop'ı ve git-scm.com'dan Git for Windows'u kur, Docker Desktop'ı açıp açık bırak. Aşağıdaki komutlar için PowerShell kullan.",
      check: "İkisi de bir sürüm numarası yazmalı:",
    },
    download: { title: "Hoffle'ı indir", body: "Bu, hoffle adında bir klasör oluşturur. Bundan sonraki her komut o klasörün içinde çalışır." },
    cloudflareTunnel: {
      title: "Cloudflare Tunnel'ını oluştur",
      items: [
        "dash.cloudflare.com'da ücretsiz hesap aç ve alan adını ekle (ya da oradan bir tane al).",
        "Zero Trust → Networks → Tunnels → Create a tunnel'a git, Cloudflared'ı seç, adını hoffle koy.",
        "Kurulum sayfasında Docker'ı seç. Komutu çalıştırma: --token'dan sonraki uzun kodu kopyala.",
        "Public hostnames bölümünde {domain} ekle: tür HTTP, adres hoffle:8730. Kaydet.",
      ],
    },
    caddy: {
      title: "Alan adını buraya yönlendir ve iki port aç",
      items: [
        "{domain} adresi bu ağın genel IP'sini (ifconfig.me'nin gösterdiğini) göstersin. duckdns.org'dan ücretsiz bir ad da olur.",
        "Modeminde 80 ve 443 (TCP) portlarını bu bilgisayara yönlendir. VPS'te bunlar zaten açıktır.",
        "Caddy HTTPS sertifikasını ilk başlatmada kendisi alır; DNS değişikliklerinin ulaşması bir saati bulabilir.",
      ],
    },
    relay: {
      title: "Ücretsiz ses aktarıcını al",
      items: [
        "dash.cloudflare.com'da Realtime → TURN Server'a git ve Create'e bas (istediğin adı ver).",
        "Sayfayı açık tut: sonraki adım Turn Token ID ve API Token değerlerini istiyor.",
      ],
    },
    env: {
      title: "Ayar dosyanı yaz",
      body: "Hoffle ayarlarını hoffle klasöründeki .env adlı dosyadan okur. Aşağıdaki komutla aç, bunu yapıştır ve BÜYÜK HARFLİ yerleri doldur.",
      unix: "Ctrl+O ve Enter ile kaydet, Ctrl+X ile kapat.",
      windows: "Not Defteri dosyayı oluşturmak isteyip istemediğini sorar: Evet de, yapıştır, kaydet, kapat.",
      paste: "Bunu yapıştır:",
      token: "TUNNEL_KODUNU_YAPISTIR",
      turnId: "TURN_TOKEN_ID_YAPISTIR",
      turnToken: "API_TOKEN_YAPISTIR",
    },
    start: { title: "Hoffle'ı başlat", body: "İlk başlatma yaklaşık 1 GB indirir ve birkaç dakika sürer. Sonrakiler saniyeler sürer." },
    claim: {
      title: "Aç ve sahiplen",
      logs: "Bu komut kurulum kodunu gösterir:",
      logsQuick: "Bu komut kurulum kodunu ve adresini gösterir:",
      lan: "Bu bilgisayarda http://localhost:8730 adresini aç (evdeki diğer cihazlardan: http://BU-BILGISAYARIN-IP-ADRESI:8730).",
      quick: "Adresin “Your Hoffle is online for friends at” yazan kutuda. Başlattıktan on saniye kadar sonra çıkar; henüz yoksa komutu tekrar çalıştır.",
      domain: "https://{domain} adresini aç.",
      code: "Bu Hoffle'ı sahiplen'i seç (ekran İngilizceyse Claim this Hoffle), kullanıcı adı ve şifre belirle, kurulum kodunu gir. Bu ilk hesap sunucunun sahibi olur ve seni, adres almayı, ses aktarıcısı anahtarlarını ve Hoffle ağına katılmayı düğmelerle yapan Kurulumu bitir sayfası karşılar.",
    },
    invite: {
      title: "Arkadaşlarını çağır",
      body: "The Hangout adında bir sunucuyla başlarsın. Sunucu Ayarları → Davetler'de Create Invite Code'a bas ve bağlantıyı arkadaşlarına gönder.",
      lanNote: "Düz http'de tarayıcılar mikrofona yalnızca bu bilgisayarın kendisinde izin verir; diğer cihazlardaki arkadaşların yazışabilir ama konuşamaz. Ses istediğinde geri gel ve dışarıdan giriş yollarından birini seç.",
      quickNote: "Unutma: hızlı tünel adresi tünel her yeniden başladığında değişir. Kalıcı bir adres istediğinde geri gel ve “Kendi alan adım”ı seç.",
    },
    voiceCheck: {
      title: "Sesi kontrol et",
      body: "Hoffle'ı aç, F12'ye bas (Console sekmesi) ve bir ses odasına gir. “no TURN relay” uyarısı yoksa aktarıcı kullanılıyor.",
    },
  },
  footer: {
    full: "Tam kurulum rehberi (İngilizce)",
    manual: "Kılavuzdaki kurulum bölümü",
    stuck: "Takıldın mı? Tam rehberde bir sorun giderme bölümü var, Hoffle topluluğunda da sorabilirsin.",
  },
};

export const SETUP_COPY: Record<SetupLang, SetupCopy> = { en, tr };
