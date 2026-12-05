import type { federation as en } from "../en/federation";

export const federation: Record<keyof typeof en, string> = {
  "federation.consent.title": "{server} sunucusuna katıl",
  "federation.consent.on": "{host} üzerinde, başka bir Hoffle",
  "federation.consent.body": "{host} bunun gerçekten sen olduğunu bilmek istiyor. Devam edersen şunları görecek:",
  "federation.consent.seesName": "Adın: {name}",
  "federation.consent.seesHandle": "Kullanıcı adın: {handle}",
  "federation.consent.seesPicture": "Profil resmin",
  "federation.consent.notShared": "E-postan, şifren, mesajların ve DM'lerin gitmez. Hesabın burada kalır; orada bu Hoffle'dan gelen bir misafirsin.",
  "federation.consent.continue": "Devam et",
  "federation.consent.cancel": "Vazgeç",
  "federation.consent.failed": "Bir şeyler ters gitti. Geri dönüp tekrar dene.",
  "federation.consent.notAllowed": "Bu Hoffle, kullanıcılarının {host} üzerindeki sunuculara katılmasına izin vermiyor. Hoffle'ının yöneticisinden izin iste.",
  "federation.server.title": "Başka Hoffle'lardan gelenler katılabilsin",
  "federation.server.desc": "Başka bir Hoffle'da hesabı olanlar yeni hesap açmadan davetle katılabilir. ad@kendi-hoffle'ı olarak görünürler. Yasaklar ve roller aynı şekilde çalışır.",
  "federation.server.on": "Başka Hoffle'lardan gelenler artık davetle katılabilir.",
  "federation.server.off": "Artık yalnızca bu Hoffle'daki hesaplar katılabilir.",
  "federation.server.error": "Bu değiştirilemedi.",
  "federation.rail.title": "{server} ({host} üzerinde)",
  "federation.rail.forget": "{server} sunucu listenden kaldırılsın mı? Orada üye olarak kalırsın.",
  "federation.badge": "Başka bir Hoffle'dan",
};
