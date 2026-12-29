# DJ Deck

![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)
![100% Offline](https://img.shields.io/badge/Network-100%25_Offline-22c55e.svg)
![Stack](https://img.shields.io/badge/Rust_+_Tauri_v2-0_ms_APO-ff3358.svg)

Consola de ecualización DJ global para todo el PC (YouTube, navegadores, juegos, Discord y reproductores) construida en **Rust + Tauri v2**, con estética de cabina de club nocturno subterráneo, **0 ms de latencia** sobre **Equalizer APO**, y analizador de espectro FFT + vúmetros estéreo L/R estilo OBS en tiempo real vía **WASAPI Loopback**.

## Características principales

- **Control híbrido Palanca + Rueda DJ sincronizada:** mueve una palanca vertical ergonómica tipo OBS/mesa de mezclas y observa cómo la rueda giratoria DJ con anillo LED rota en tiempo real (también puedes arrastrar la rueda, usar la rueda del ratón para pasos finos de `0.5 dB`, o hacer doble clic para volver a `0.0 dB`).
- **Isolator DJ de 4 canales (`Ganancia hasta +20 dB`, `Bajos 95 Hz`, `Medios 1 kHz`, `Agudos 8.5 kHz`)** con botones **Kill (`-24 dB`)** instantáneos por banda.
- **Ecualizador gráfico/paramétrico de 10 bandas (`31 Hz` – `16 kHz`, hasta `+15 dB`)** con mini-ruedas sincronizadas, faders verticales con marcas de escala y curva matemática Biquad exacta en vivo.
- **Analizador FFT de 32 bandas + Master L/R estilo OBS:** captura en vivo el audio del sistema vía WASAPI Loopback en Rust puro (sin drivers virtuales), con indicadores de retención de pico (*peak hold*), aviso `CLIP` y detección automática al cambiar de salida de audio.
- **Botón de Apagado Maestro (`tecla P`) + Modo Seguro para Juegos:** un clic limpia todos los filtros de `dj_deck.txt`, libera por completo la captura WASAPI Loopback y detiene el renderizado del espectro (`0 %` CPU/GPU, audio 100 % original). Además, al minimizar la ventana o abrir un juego en pantalla completa, la captura WASAPI y el canvas se pausan automáticamente.
- **Protección Anti-Clip opcional + Bypass A/B (`tecla B`) + Desvincular APO en 1 clic:** compara audio crudo vs ecualizado al instante o restaura `config.txt` de Windows sin filtros.
- **Perfiles integrados + presets propios:** `Flat`, `KZ ZS10 Pro X`, `FreeBuds 6i`, `Club 3AM`, `Bass Monster`, `YouTube Voz`, `FPS / Pasos`, `Modo Noche` y guardado local ilimitado.
- **3 modos de iluminación de cabina:** `Búnker 3AM` (carmesí/ámbar), `Afterglow` (cian láser/magenta) y `Vinyl Rosa` (fucsia club/esmeralda).
- **100% offline y privado:** cero cuentas, cero telemetría, cero conexiones salientes desde la aplicación.

## Requisitos en Windows

1. Instala **[Equalizer APO](https://sourceforge.net/projects/equalizerapo/)** (open-source GPL, 0 ms de latencia) una sola vez y marca tus salidas de audio (altavoces, jack/DAC o auriculares Bluetooth) en su selector de dispositivos (`DeviceSelector.exe`).
2. Abre `DJDeck.exe` y pulsa **Vincular APO** (añade automáticamente la línea `Include:` apuntando a `C:\ProgramData\dj-deck\dj_deck.txt` con permisos de lectura para `LOCAL SERVICE` y reinicia el servicio de audio). A partir de ahí, `DJ Deck` funciona sin permisos de administrador y con recarga instantánea en tiempo real.

## Compilación desde código fuente

```powershell
# 1. Instalar dependencias del frontend y compilar bundle
npm install
npm run build

# 2. Configurar toolchain (copia src-tauri/.cargo/config.example.toml a config.toml si usas MinGW GNU)
cd src-tauri
cargo build --release
```

## Deck Suite (GPL-3.0-or-later)

| App | Función |
| --- | --- |
| **Music Deck** | Reproductor Hi-Fi local con motor Rust (`symphonia` + `cpal`), EQ 10 bandas, letras `.lrc` y Modo DJ DSP offline |
| **DJ Deck** | Consola DJ ecualizadora global para todo el sistema sobre Equalizer APO + espectro FFT WASAPI |
| **Homelab Deck** | Panel local de discos, red LAN/ZeroTier, VPN, Zima/Syncthing y lanzador de apps |
| **Duplicate Deck** | Detector visual y matemático de archivos/fotos/videos duplicados |
| **Merge Deck** | Organizador seguro sin borrado con vista previa de fusiones |
| **Universe Switcher** | Cambiador local de temas y fondos de escritorio |
| **EcoWatt Tracker** | Monitor local de consumo eléctrico y coste estimado |

## Contribuciones

Las mejoras, correcciones y nuevos perfiles de auriculares son bienvenidos: abre un **Pull Request** o un **Issue** respetando la filosofía 100% offline y la licencia copyleft del proyecto.

## Licencia

Distribuido bajo la licencia **GNU General Public License v3.0 o posterior (`GPL-3.0-or-later`)**. Consulta el archivo [LICENSE](LICENSE) para más detalles.

Copyright (c) 2026 JHT (DJCUCARACHA)
