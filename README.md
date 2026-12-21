# SysDash

Panel de monitoreo del sistema de escritorio, implementado en Rust. La aplicación se ejecuta de forma nativa en Linux y no inicia Electron, Node.js ni un servidor web.

![Dashboard Preview](./screenshots/dashboard.png)

## Funciones

- Tarjetas de CPU, memoria y red con acceso directo a sus gráficos.
- Colores de Caelestia y acentos diferenciados para cada recurso.
- Reloj con dígitos que caen al cambiar los segundos, minutos y horas.
- Modo claro y oscuro con transición radial desde el botón de la barra lateral. La elección se guarda en SysDash y conserva los acentos de Caelestia.
- Barra lateral integrada al marco. Usá el botón junto a SysDash para contraerla y el logo para expandirla.
- Historial por núcleo lógico con carga y frecuencia. Si el controlador no informa el uso de GPU, se muestra su frecuencia cuando está disponible.
- Gráficos de RAM y swap con escala ajustada al intervalo visible. Los discos muestran su ocupación y espacio libre. Los montajes de solo lectura se listan por separado.
- Tráfico de red, ping, jitter y totales por interfaz. Hacé clic en una interfaz para copiar la IP.
- Cinco procesos principales por CPU o memoria, con un historial de actividad por proceso.
- Búsqueda por programa, PID, comando o usuario. Seleccioná una fila para abrir el panel lateral de detalles. Podés desplazarte por el contenido y presionar Esc para volver.
- Gráficas de uso e historial local.
- Historial persistido en SQLite.

En la lista de procesos, la escala de CPU llega al rojo con el 3 % de la capacidad del equipo. En **Configuración → Procesos**, el deslizador de RAM permite elegir un umbral del 1 % al 50 % de la memoria total. La posición **Auto** conserva la escala relativa al proceso que más memoria consume en la lista visible.

Los sonidos de navegación y de apertura y cierre de detalles se pueden silenciar con el interruptor al pie de la barra lateral. La preferencia se guarda localmente. La reproducción usa `pw-play` o `paplay` si están disponibles.

## Configuración

Abrí el engranaje de la barra lateral o usá `Ctrl + ,`. Cerrá con `Esc`, con **Listo** o haciendo clic fuera del panel.

- **Monitor** permite elegir entre 3 s, 1 s y 0,5 s por muestra. Podés pausar al perder el foco, reducir el movimiento y consultar cuánta CPU y memoria usa SysDash. Con `Ctrl + P` pausás o reanudás el muestreo durante la sesión. El reloj sigue funcionando.
- **Apariencia** permite alternar entre Caelestia y la paleta predeterminada de SysDash desde **Paleta activa**. Ofrece vistas previas de los temas, un fondo sólido y controles de sonido y movimiento.
- **Procesos** permite elegir la densidad de las filas, ocultar argumentos y bloquear la finalización de procesos. Por defecto, para terminar un proceso tenés que confirmar con un segundo clic dentro de cuatro segundos.
- **General** permite elegir el idioma (español o inglés), la vista inicial, el reloj de 12 o 24 horas, la temperatura en °C o °F y la velocidad de red en bytes o bits por segundo.

Las preferencias se guardan automáticamente en SQLite. **Restablecer** pide confirmación y conserva el historial de mediciones.

## Requisitos para compilar

- Rust 1.95 o posterior y Cargo (edición 2024).
- X11 o Wayland con Vulkan u OpenGL. SysDash prefiere la GPU de bajo consumo con Vulkan y reintenta con OpenGL si falla la inicialización. Para forzar OpenGL, ejecutá `SYSDASH_OPENGL=1 sys-dashboard`.

## Compilar y ejecutar

```sh
cargo run --release
```

Para instalar o actualizar el ejecutable, el lanzador y los íconos en tu perfil de Linux, ejecutá `./install-local.sh`. El lanzador de usuario abre `~/.local/lib/sys-dashboard/sys-dashboard` y tiene prioridad sobre el del sistema.

La base SQLite se guarda en `~/.local/share/sys-dashboard/database.sqlite` (o en el directorio de datos local equivalente del sistema).

## Arch Linux

El paquete `PKGBUILD` compila e instala el ejecutable Rust directamente, sin Node.js ni Electron.

## Organización del código

`src/main.rs` prepara la ventana y el motor gráfico. `src/app.rs` inicializa el estado compartido de SysDash. Los módulos de `src/app/` se reparten el resto del trabajo.

| Para cambiar | Empezá por |
| --- | --- |
| Navegación, ciclo de actualización y distribución de páginas | `shell.rs` |
| Panel general y páginas de hardware | `dashboard.rs`, `views/` |
| Lista de procesos, filtros y detalle individual | `processes.rs`, `drawer.rs` |
| Muestreo, lecturas de Linux y consultas de red en segundo plano | `sampling.rs`, `sensors.rs`, `network_probe.rs` |
| Base de datos e historial persistente | `database.rs` |
| Configuración, controles y preferencias | `settings.rs`, `settings/` |
| Gráficos, tarjetas, reloj, iconos y unidades | `charts.rs`, `widgets.rs`, `clock.rs`, `icons.rs`, `format.rs` |
| Paleta, cambios de tema, animaciones y sonido | `palette.rs`, `theme.rs`, `liquid.rs`, `feedback.rs` |

Las pruebas unitarias están junto al código que cubren. Durante las pruebas, la aplicación usa SQLite en memoria. Para revisar los cambios localmente, ejecutá los siguientes comandos.

```sh
cargo fmt --check
cargo clippy --locked --all-targets
cargo test --locked
```
