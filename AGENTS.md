# AGENTS.md

App de escritorio en Rust que muestra el diff de git de un repositorio: qué ficheros
han cambiado y el diff de cada uno. Se desarrolla por iteraciones pequeñas.

## Cómo trabajar

```sh
cargo run -- /ruta/al/repo   # abre ese repo (cualquier subcarpeta vale)
cargo run                    # sin ruta: al arrancar pide elegir carpeta
cargo test                   # tests del parser de diffs (src/diff.rs)
```

- Textos de la interfaz en **español**; código, identificadores y comentarios en **inglés**.
- El hook global de pre-commit pide confirmar el autor; en este repo ya está aprobado
  (`.git/.name_and_email_approved`).
- Antes de dar algo por terminado: `cargo build` sin warnings, `cargo test` en verde, y
  si cambia la UI, arrancarla y mirarla (captura de pantalla).

## Estructura

| Fichero | Qué hace |
|---|---|
| `src/main.rs` | Arranque: argumentos, ventana (barra de título personalizada en macOS). |
| `src/app.rs` | Estado de la app y lógica sin dibujo: refresco, selección, ámbito, saltos entre bloques, atajos. |
| `src/git.rs` | Llamadas al CLI de `git`: estado, numstat, rama, último commit, diff de un fichero. |
| `src/diff.rs` | Parser de diff unificado → bloques, líneas, palabras cambiadas y filas para vista unificada / lado a lado. Tiene tests. |
| `src/highlight.rs` | Resaltado de sintaxis con syntect y tema propio. |
| `src/theme.rs` | Paleta de colores, fuentes del sistema y estilo de egui. |
| `src/widgets.rs`, `src/icons.rs` | Botones, control segmentado, etiquetas de estado, barras +/−, iconos dibujados a mano. |
| `src/ui/` | Vistas: `mod.rs` (barra superior y de estado), `sidebar.rs`, `diff_view.rs`. |
| `design/` | Propuesta visual de referencia (`propuesta-ui-v1.png` y su HTML). |

## Decisiones

### Stack
- **GUI: eframe/egui** (0.38). Es lo mismo que usa SolidCraft (que lleva una copia propia
  de egui 0.37). El API de 0.38 usa `App::ui(&mut self, ui, frame)` y `egui::Panel::{top,left,…}.show(ui, …)`.
- **Renderizador: wgpu** (el de por defecto de eframe; Metal/DX12/Vulkan). No usamos `glow`
  (OpenGL, obsoleto en macOS).
- **Diálogo de carpeta: `rfd`** (nativo en cada plataforma).
- **Git a través del CLI `git`**, no `git2`/`gix`: sin dependencias nativas que compilar, y el
  resultado es idéntico a lo que ve el usuario en terminal. Requisito: `git` instalado.
- **Resaltado de sintaxis: `syntect` con `default-fancy`** (regex en Rust puro, sin oniguruma).
  Tema propio en `highlight.rs` con la paleta de la propuesta. Por encima de 5.000 líneas
  no se resalta, para no bloquear la UI.

### Comportamiento
- La ruta se puede pasar como argumento; si no, se pide carpeta al abrir. Se resuelve a la
  raíz del repo (`git rev-parse --show-toplevel`).
- Tres ámbitos (pestañas de la barra lateral):
  - **Todos**: árbol de trabajo contra `HEAD` (o contra el árbol vacío si aún no hay commits).
  - **Staged**: `git diff --cached`.
  - **Sin stage**: árbol de trabajo contra el índice, más los ficheros sin seguimiento.
- Los ficheros sin seguimiento se muestran como añadidos enteros (`git diff --no-index /dev/null <f>`).
- **Refresco automático cada 2 s** (`REFRESH_EVERY` en `app.rs`), por sondeo y en el hilo de la UI.
  Si el diff del fichero seleccionado no cambia, no se vuelve a parsear ni se pierde el scroll.
- Si el fichero seleccionado desaparece, se selecciona el primero visible.
- Atajos: `⌘R` refrescar, `⌘O` abrir, `⌘P` filtrar, `j/k` (o flechas) fichero, `n/p` bloque,
  `v` cambiar vista, `Esc` sale del filtro. En Windows/Linux `⌘` es `Ctrl`.

### Diseño visual
- Referencia: `design/propuesta-ui-v1.png`. Tema oscuro, acento morado `#a78bfa`, verde/rojo
  para añadido/borrado, ámbar para modificado, azul para sin seguimiento. Todos los colores
  están en `theme.rs`.
- Fuentes del sistema cuando existen (SF Pro / SF Mono en macOS, Segoe UI / Cascadia o
  Consolas en Windows, Inter / JetBrains Mono / DejaVu en Linux); si no, las de egui.
- En macOS el contenido ocupa también la barra de título (transparente); la barra superior
  deja hueco a los semáforos y sirve para arrastrar la ventana (doble clic maximiza).
- El diff se pinta con `ScrollArea::show_rows` y filas de altura fija (`ROW_H`), así solo se
  dibuja lo visible y saltar a un bloque es una cuenta (`fila × ROW_H`).
- Vista lado a lado: los bloques de líneas borradas y añadidas se emparejan fila a fila; la
  palabra cambiada se resalta comparando prefijo y sufijo comunes de cada pareja.

## Pendiente / ideas
- Mover las llamadas a git a un hilo aparte (en repos grandes el sondeo puede notarse).
- Vigilar el sistema de ficheros (`notify`) en lugar de sondear.
- Scroll horizontal en la vista lado a lado (ahora el texto largo se corta).
- Hacer stage / unstage desde la app.
- Comprobar en Windows y Linux (solo se ha probado en macOS).
