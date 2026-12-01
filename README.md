# Chaos Faction 2 — Native Rust Reimplementation

Reimplementación nativa en **Rust + `macroquad` + `steamworks-rs`** de *Chaos Faction 2* con arquitectura estrictamente desacoplada (`core/`, `net/`, `render/`, `app/`) y multijugador **Host-Cliente autoritativo (Listen Server)** a tick fijo de **38 Hz** (interpolado suavemente a los Hz del monitor).

## Arquitectura

- `src/core/`: Simulación pura y determinista a 38 Hz (`WorldState`, física AABB fiel a `genericwalk`/`DefineSprite_2000`, FSM de combate, 45 armas data-driven, IA `choose`/`AIwalk`, 15 mapas oficiales, modos Deathmatch y Survival). **Cero dependencias de `macroquad` o `steamworks`.**
- `src/net/`: Capa de red abstraída detrás de `trait NetTransport` + protocolo binario `postcard`.
  - `SteamTransport` (`feature = "steam"`): *Steam Networking Sockets* (AppID `480` / Spacewar) sobre Valve SDR relays (sin VPN ni abrir puertos).
  - `LoopbackTransport`: Transporte en memoria para partidas locales/offline y tests de integración.
- `src/render/`: Único módulo acoplado a `macroquad`. Renderizador modular 2D por piezas (atlases PNG recortados ≤ 2048×2048), cámara dinámica con *screenshake*, VFX por `SimEvent`, HUD y audio nativo OGG/WAV.
- `src/app/`: Orquestación de `HostSession` / `ClientSession`, menús, selector de personajes (42 luchadores), selector de arenas (15 mapas) y lobby Steam.
- `tools/extract_cf2.py`: Pipeline offline que extrae mapas, armas, atlases PNG y audio OGG/WAV desde `chaos_faction_2.swf` y `./cf2_extracted`.

## Compilación y ejecución

### 1. Re-extraer assets (si hace falta regenerar `./assets/`)
```bash
python3 tools/extract_cf2.py
```

### 2. Compilar y ejecutar (con Steam Networking Sockets — Linux / Windows)
Asegúrate de tener Steam abierto y `steam_appid.txt` (`480`) junto al binario:
```bash
cargo run --release
```

### 3. Compilar sin Steam (modo offline / CI / base futura para Android)
```bash
cargo build --no-default-features
```

### 4. Ejecutar tests de integración (simulación, física, armas, mapas y red Host-Cliente)
```bash
cargo test
```

## Controles
- **Moverse:** `Flechas` o `A` / `D`
- **Saltar / Doble Salto (Boost):** `Arriba`, `W` o `Espacio`
- **Escudo (suelo) / Stomp (aire):** `Abajo` o `S`
- **Dodge Roll:** `Abajo` + `Izquierda`/`Derecha`
- **Puñetazo / Arma principal:** `Z` o `J`
- **Patada / Ataque secundario:** `X` o `K`
- **Side-Swipe aéreo:** `Z` + `X` en el aire
- **Soltar arma:** `Q`, `E` o `G`
- **Ataque sin arma (con arma equipada):** `Shift`
- **Taunt:** `T` | **Silenciar audio:** `M`
