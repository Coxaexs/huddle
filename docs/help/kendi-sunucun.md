# Kendi Hoffle'ını kur

## Neden kendi Hoffle'ın?

chat.hoffle.online herkese açık ve ücretsiz; çoğu grup için o yeter. Kendi Hoffle'ını kurarsan her şey senin bilgisayarında durur: mesajlar, yüklenen dosyalar, hesaplar. Sunucunun yöneticisi sensin, kimin girebileceğine sen karar verirsin.

Kurmak için programcı olman gerekmez. Komutları kopyalayıp yapıştırman yeterli. Hangi adımları izleyeceğini bilmiyorsan **[Kurulum yardımcısı](/tr/setup)** üç soruyla sana özel bir liste çıkarır: komutlar, kopyala düğmeleri ve hazır ayar dosyası.

Ne lazım:

- Açık kalan bir bilgisayar: evdeki bir sunucu, eski bir dizüstü, Raspberry Pi 4/5 ya da ucuz bir VPS. 2 GB bellek rahat yeter.
- Yaklaşık 3 GB boş disk (yüklenen dosyalar için biraz daha).
- 15 dakika.

## 1. Docker'ı kur

Hoffle Docker içinde çalışır, başka hiçbir şeyi elle kurmazsın.

- **Linux**: terminale şunu yapıştır, sonra oturumu kapatıp yeniden aç:

  ```bash
  curl -fsSL https://get.docker.com | sh
  ```

  ```bash
  sudo usermod -aG docker $USER
  ```

- **Mac / Windows**: [Docker Desktop](https://www.docker.com/products/docker-desktop/)'ı kur ve açık bırak. Windows'ta [Git for Windows](https://git-scm.com/download/win)'u da kur.

Çalıştığını şu iki komutla kontrol et; ikisi de bir sürüm numarası yazmalı:

```bash
docker --version
```

```bash
docker compose version
```

## 2. Hoffle'ı indir ve başlat

```bash
git clone https://github.com/Coxaexs/huddle.git hoffle
```

```bash
cd hoffle
```

```bash
docker compose up -d
```

İlk başlatma Hoffle'ı indirir (yaklaşık 1 GB) ve birkaç dakika sürer. Sonraki başlatmalar saniyeler sürer.

## 3. Sunucunu sahiplen

Şu komut sana adresi ve bir **kurulum kodu** gösterir:

```bash
docker compose logs hoffle
```

Tarayıcıda `http://localhost:8730` adresini aç (Hoffle başka bir bilgisayardaysa o bilgisayarın IP adresiyle). **Bu Hoffle'ı sahiplen**'i seç (ekran İngilizceyse **Claim this Hoffle**), kullanıcı adı ve şifre belirle, kurulum kodunu gir. Bu ilk hesap sunucunun sahibi ve yöneticisi olur.

Hoffle **The Hangout** adında hazır bir sunucuyla başlar: birkaç yazı ve ses kanalı var, sahibi de sensin. Adını ve resmini **Sunucu Ayarları**'ndan değiştirebilirsin. Arkadaşlarını çağırmak için **Sunucu Ayarları → Davetler**'de **Create Invite Code**'a bas (bu düğme şimdilik İngilizce). İlk hesaptan sonra herkesin kayıt olmak için bir davet koduna ihtiyacı var.

Sahiplendikten hemen sonra **Kurulumu bitir** sayfası açılır (sonradan yönetim panelindeki **Setup** sekmesinde). Aşağıdaki adımların çoğunu düğmelerle yapar: tek tıkla internet adresi, Cloudflare Tunnel kodu, ses aktarıcısı anahtarları ve Hoffle ağına katılma.

Kodu kaybettiysen:

```bash
docker exec hoffle cat /app/state/secrets.env
```

## 4. Arkadaşların için internete aç

Aynı Wi-Fi'daki arkadaşların `http://<ip-adresin>:8730` ile hemen girebilir. Dışarıdakiler için `https://` ile başlayan bir adres gerekir: tarayıcılar mikrofona yalnızca güvenli sayfalarda izin verir. `http://` ile sohbet çalışır ama sesli konuşma çalışmaz.

Üç yol var, üçü de ücretsiz. İlk ikisinde modeminde **hiçbir ayar değiştirmezsin** (internet sağlayıcın CGNAT kullanıyorsa da çalışır).

| | Ne elde edersin | Hesap ya da alan adı | Modem ayarı |
| --- | --- | --- | --- |
| **A. Hızlı tünel** | Tek komutla `https://rastgele-kelimeler.trycloudflare.com` | Gerekmez | Gerekmez |
| **B. Cloudflare Tunnel** | Kalıcı `https://chat.alanadin.com` | Ücretsiz Cloudflare hesabı + alan adı | Gerekmez |
| **C. Caddy ile kendi alan adın** | Kalıcı `https://chat.alanadin.com` | Alan adı (DuckDNS'ten ücretsizi de olur) | 80 ve 443 portlarını yönlendir |

**En kolayı:** Kurulumu bitir sayfasındaki **Anında adres al** düğmesi aşağıdaki A seçeneğini senin yerine başlatır; adres orada ve `docker compose logs hoffle` içinde görünür. Hoffle yeniden başladığında tünel de kendiliğinden geri gelir (yeni bir adresle).

**A. Hızlı tünel: bu akşam dene**

```bash
docker compose --profile quicktunnel up -d
```

```bash
docker compose logs hoffle
```

On saniye kadar sonra kayıtlarda adresinin olduğu bir kutu çıkar: **Your Hoffle is online for friends at: https://...trycloudflare.com**. O bağlantıyı arkadaşlarına gönder, bu kadar. Tek dezavantajı: adres rastgeledir ve tünel her yeniden başladığında (bilgisayar yeniden başlarsa ya da `docker compose down` dersen) değişir. İlk akşam için harika, her gün kullanmak için B ya da C daha iyi.

**B. Cloudflare Tunnel: kalıcı adres, port açmadan**

1. [Cloudflare](https://dash.cloudflare.com/sign-up)'de ücretsiz hesap aç ve alan adını ekle (yoksa oradan yıllık yaklaşık 10 dolara alabilirsin).
2. **Zero Trust → Networks → Tunnels → Create a tunnel**, **Cloudflared**'ı seç, `hoffle` gibi bir isim ver.
3. Kurulum sayfasında **Docker**'ı seç; gösterdiği komutu çalıştırma, sadece `--token`'dan sonraki uzun kodu kopyala.
4. **Public hostnames** bölümünde bir adres ekle: alt alan `chat`, alan adın, tür **HTTP**, adres `hoffle:8730`.
5. `hoffle` klasöründeki `.env` dosyasına (yoksa `.env.example`'ı kopyala) şunları yaz:

   ```
   CLOUDFLARE_TUNNEL_TOKEN=kopyaladığın uzun kod
   PUBLIC_URL=https://chat.alanadin.com
   ```

6. Başlat:

   ```bash
   docker compose --profile tunnel up -d
   ```

**C. Caddy ile kendi alan adın**

1. Alan adın genel IP adresini göstersin (ücretsiz [DuckDNS](https://www.duckdns.org) olur).
2. Modeminde **80** ve **443** portlarını Hoffle bilgisayarına yönlendir.
3. `.env` dosyasına:

   ```
   HOFFLE_DOMAIN=chat.alanadin.com
   PUBLIC_URL=https://chat.alanadin.com
   ```

4. Başlat:

   ```bash
   docker compose --profile https up -d
   ```

Caddy HTTPS sertifikasını kendisi alır ve yeniler.

**playit.gg?** Ücretsiz planı düz TCP/UDP tüneli verir; HTTPS tünelleri ücretli Premium'da. Tarayıcılar mikrofon için HTTPS istediğinden ücretsiz playit tek başına yetmez; A ya da B'yi kullan.

## 5. Herkes birbirini duysun (ücretsiz aktarıcı)

Ses doğrudan tarayıcılar arasında gider ve çoğu ev ağında çalışır. Ama mobil veri, okul ya da iş yeri Wi-Fi'ı gibi katı ağlardaki arkadaşların odaya girer, bazı kişileri duyamaz. Bunu bir **aktarıcı (TURN)** çözer. Cloudflare'in ayda 1000 GB'a kadar ücretsiz bir aktarıcısı var:

1. [Cloudflare panelinde](https://dash.cloudflare.com) **Realtime → TURN Server → Create**'e bas.
2. Gösterilen **Turn Token ID** ve **API Token**'ı `.env`'e yaz:

   ```
   CLOUDFLARE_TURN_KEY_ID=Turn Token ID
   CLOUDFLARE_TURN_API_TOKEN=API Token
   ```

3. Hoffle'ı yeniden başlat:

   ```bash
   docker compose up -d
   ```

İstersen bu iki değeri `.env` yerine Kurulumu bitir sayfasına da yapıştırabilirsin: önce Cloudflare'le denenir, sonra kaydedilir, yeniden başlatma gerekmez.

Port yönlendirmesi ya da başka bir program gerekmez. Sesli odaya giren herkese kısa ömürlü kendi aktarıcı girişi verilir; API anahtarı sunucundan hiç çıkmaz.

## Hoffle ağına katıl

Hoffle'lar birbirine bağlanabilir: başka bir Hoffle'da (örneğin chat.hoffle.online) hesabı olanlar yeni hesap açmadan senin sunucularına katılabilir, seninkiler de onlarınkine. Giriş ekranında **Başka bir Hoffle'da hesabın mı var?** kutusundan ya da bir davetle girerler ve `ad@kendi-hoffle'ı` olarak görünürler. Kurulumu bitir sayfasında (ya da yönetim panelinin **Federation** sekmesinde) **Her Hoffle**'ı seç; sonra her sunucu **Sunucu Ayarları → Access**'te "Başka Hoffle'lardan gelenler katılabilsin" kutusuyla kendisi karar verir.

## Güncelleme ve yedek

Güncellemek için `hoffle` klasöründe:

```bash
git pull
```

```bash
docker compose pull
```

```bash
docker compose up -d
```

Yedek almak için `hoffle/state` klasörünü kopyalaman yeter: hesaplar, mesajlar ve yüklenen dosyaların hepsi orada. Daha ayrıntılı bilgi, sorun giderme ve isteğe bağlı eklentiler (müzik botu, Discord köprüsü, büyük ses odaları için LiveKit) [İngilizce kurulum rehberinde](/docs/self-hosting).
