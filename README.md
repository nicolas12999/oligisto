# Óxido

Un navegador web de escritorio escrito en Rust, sobre el motor
[Gosub](https://github.com/gosub-io/gosub-engine). La interfaz es
[egui](https://github.com/emilk/egui) y las páginas las pinta
[Vello](https://github.com/linebender/vello) en la GPU. No hay GTK, Qt ni ningún webview.

Está empezando: sirve para leer páginas y rellenar formularios sencillos, no para el día a día.

## Compilar y ejecutar

Hace falta [rustup](https://rustup.rs), un compilador de C y una GPU con Vulkan (o Mesa, que
también lo hace por software). No se necesita ninguna biblioteca de desarrollo del sistema.

```bash
cargo run --release                      # página de inicio
cargo run --release -- gosub.io          # abre una dirección
cargo run -- --perfil /tmp/prueba        # con un perfil aparte
```

`rust-toolchain.toml` fija la versión de Rust. La primera compilación descarga y compila el
motor entero, y tarda unos minutos.

El perfil se guarda en `~/.local/share/oxido-browser`. `RUST_LOG=debug` muestra lo que hace el
motor.

## Qué hace ya

- Pestañas, historial, recarga, zoom y página de inicio.
- Barra de direcciones que distingue direcciones de búsquedas (`? texto` fuerza la búsqueda) y
  sugiere marcadores y páginas visitadas.
- Marcadores, cookies, historial y `localStorage` guardados en disco.
- Formularios, portapapeles, menú contextual y descargas.
- Páginas de error que explican qué ha pasado, también con certificados no válidos.

| Atajo | |
|---|---|
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Mayús+T` | Abrir, cerrar y reabrir pestaña |
| `Ctrl+Tab`, `Ctrl+1`…`9` | Cambiar de pestaña |
| `Ctrl+L` o `Alt+D` | Ir a la barra de direcciones |
| `Alt+←` / `Alt+→` | Atrás y adelante |
| `Ctrl+R` o `F5`, `Ctrl+Mayús+R` | Recargar, y recargar sin caché |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom |
| `Ctrl+D` | Añadir o quitar el marcador |
| `Ctrl+clic` o clic central | Abrir el enlace en otra pestaña |

## Qué falta

- **JavaScript.** El motor tiene un primer soporte con V8, desactivado aquí: solo funciona sin
  aislar el proceso que pinta la página.
- **Aislar el renderizado.** En Linux el motor ejecuta la red, las cookies, el almacenamiento y la
  decodificación de imágenes en procesos restringidos, pero con Vello el HTML y el CSS se procesan
  en el proceso principal. Tenlo en cuenta antes de abrir páginas en las que no confías.
- Buscar en la página, seleccionar texto, selectores de fecha y color, navegación privada y
  recuperar las pestañas al volver a abrir.
- Audio, vídeo, animaciones y transformaciones CSS: todavía no están en el motor.

## El código

| Archivo | |
|---|---|
| `src/main.rs`, `src/cli.rs` | Arranque y línea de órdenes |
| `src/engine.rs` | Arranca Gosub, crea pestañas y trae sus eventos al hilo de la interfaz |
| `src/gpu.rs` | Presta a Vello el dispositivo wgpu de egui |
| `src/app.rs`, `src/app/ui.rs` | Estado del navegador, atajos y ventana |
| `src/tab.rs`, `src/keys.rs` | Cada pestaña, y la traducción del teclado |
| `src/address.rs` | Dirección o búsqueda |
| `src/pages.rs`, `src/load_error.rs` | Páginas de inicio y de error |
| `src/profile.rs`, `src/downloads.rs` | Datos en disco y descargas |

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

### Actualizar el motor

Gosub no publica versiones, así que `Cargo.toml` lo fija a un commit. Para cambiarlo:

1. Pon el commit nuevo en el `rev` de las tres dependencias `gosub_*`.
2. Copia el `[patch.crates-io]` del `Cargo.toml` del motor: Cargo no hereda los parches de una
   dependencia.
3. Comprueba que `eframe` y `vello` siguen en las mismas versiones que usa el motor, porque
   comparten los tipos de wgpu.
