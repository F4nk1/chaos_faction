# Chaos Faction 2 — Native Rust 2× Vector HD Reimplementation

Reimplementación nativa desde cero en **Rust + `macroquad` + `steamworks-rs`** de *Chaos Faction 2*, con fidelidad matemática y visual directa sobre los vectores y scripts originales del `.swf`, arquitectura estrictamente desacoplada (`core/`, `net/`, `render/`, `app/`) y multijugador **Host-Cliente autoritativo (Listen Server)** a tick fijo de **38 Hz** interpolado suavemente a los Hz del monitor.

## Características principales

- **Pipeline Gráfica 2× Vector HD (`tools/extract_cf2.py`):**
  - Rasterización vectorial directa desde los `DefineShape` SVGs originales vía `rsvg-convert` a **2× HD** (`texel_scale = 0.5`), preservando al subpíxel los pivotes `(0, 0)` de Flash y las máscaras nativas `ClipDepth` / `setMask` mediante `<clipPath>` SVG.
  - Aislamiento quirúrgico de piezas modulares (`body_1..42` sin gorros/pelos duplicados, `eyes_1..49` y `mouth_1..49` independientes con expresiones dinámicas `idle`/`attack`/`fall`/`dead`, `feet_1..49`, `hand_1..49`, `hair_1..49`, `hat_1..49`) y armas limpias sin manos horneadas ni láser estático de 600 px en el Sniper Rifle.
- **Ensamblaje Matricial Afín 2×3 (`src/render/animations.rs`, `src/render/puppet.rs`):**
  - Renderizado por `draw_mesh` usando las **118 animaciones `PlaceObject2` reales** extraídas de `DefineSprite_2326_p` + ciclo real de caminata de 23 fotogramas (`walk_lleg` / `walk_rleg`).
  - Cada luchador sujeta las 45 armas con **sus propias manos personalizadas** usando las matrices exactas `hand_grips` extraídas de `DefineSprite_2053`.
- **15 Arenas Oficiales en 3 Capas HD (`assets/maps/`):**
  - `sky_01..15.png` (fondo con parallax 1/3 y cobertura panorámica 16:9/21:9), `stage_01..15.png` (escenario ilustrado real sin rectángulos sólidos artificiales, incluyendo `DefineSprite_3375` para *Chaos Tower*) y `fg_01..15.png` (capa frontal por delante de los jugadores).
- **Contenido y Jugabilidad Completa (`src/core/`):**
  - **Modo Campaña de 15 Niveles** (Zonas 1, 2 y 3 culminando contra Minigons y el jefe **Hypergon** en *Chaos Tower*), **Deathmatch** (*Last Standing*, *Kill Count*, *Timed Match*, *Capture the Plunger*) y **Survival**.
  - **45 armas** con ataques primario (`Z`) y secundario (`X`) diferenciados (p. ej. estocada vs lanzamiento de Tridente/Lanza, abanico triple de Ninja Stars, corte vs orbe de Dark Energy), **Wind-up Punch (`punch4` / KAPOW!)** manteniendo `Z`, reglas canónicas de personajes sin pies y **Editor Modular de 7 Piezas** con vista previa HD en vivo y probador de armas.
- **Red Autoritativa Steam (`src/net/`):**
  - Abstraída tras `trait NetTransport` + protocolo binario `postcard`.
  - `SteamTransport` (`feature = "steam"`): *Steam Networking Sockets* + Steam Lobbies (`AppID 480` / Spacewar) sobre relés SDR de Valve (jugar entre amigos sin VPN ni abrir puertos).
  - `LoopbackTransport`: Transporte determinista en memoria para partidas locales/offline y suite de tests.

## Estructura del proyecto

- `src/core/`: Simulación pura y determinista a 38 Hz (**cero dependencias de `macroquad` o `steamworks`**).
- `src/net/`: `trait NetTransport`, protocolo `ClientMessage`/`ServerMessage`, `steam.rs` y `loopback.rs`.
- `src/render/`: Único módulo acoplado a `macroquad` (atlases 2× HD, rig matricial 2×3, arenas de 3 capas, cámara dinámica, VFX, HUD y audio OGG/WAV).
- `src/app/`: `HostSession` / `ClientSession`, Campaña, Editor de Personajes de 7 piezas y Lobby Steam.
- `tools/extract_cf2.py`: Extractor reproducible 2× Vector HD desde `chaos_faction_2.swf` + `./cf2_extracted`.

## Compilación y ejecución

### 1. Re-extraer assets 2× HD (opcional; `./assets` ya está generado)
```bash
python3 tools/extract_cf2.py
```

### 2. Compilar y ejecutar (con Steam Networking Sockets — Linux / Windows)
Con el cliente de Steam abierto (`steam_appid.txt` con `480` incluido en la raíz):
```bash
cargo run --release
```

### 3. Compilar sin Steam (modo portable / CI / base futura para Android)
```bash
cargo build --no-default-features
```

### 4. Ejecutar tests de integración
```bash
cargo test
```

## Controles en partida
- **Moverse:** `Flechas` o `A` / `D`
- **Saltar / Doble Salto (Boost):** `Arriba`, `W` o `Espacio`
- **Escudo (suelo) / Stomp (aire):** `Abajo` o `S`
- **Dodge Roll:** `Abajo` + `Izquierda`/`Derecha`
- **Ataque primario / Mantener para Wind-up KAPOW!:** `Z` o `J`
- **Patada / Ataque secundario del arma:** `X` o `K`
- **Side-Swipe aéreo:** `Z` + `X` en el aire
- **Soltar arma:** `Q`, `E` o `G`
- **Ataque cuerpo a cuerpo teniendo arma:** `Shift`
- **Taunt:** `T` | **Silenciar audio:** `M` | **Ver hitboxes/colisionadores:** `F3`
