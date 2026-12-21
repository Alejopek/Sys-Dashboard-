# SysDash

Panel de monitoreo del sistema de escritorio, implementado en Rust. La aplicación se ejecuta de forma nativa en Linux y no inicia Electron, Node.js ni un servidor web.

![Dashboard Preview](./screenshots/dashboard.png)

## Funciones

- Tarjetas de CPU, memoria y red con acceso directo a sus gráficos.
- Colores de Caelestia y acentos diferenciados para cada recurso.
- Tráfico de red por segundo.
- Cinco procesos principales por CPU o memoria, con un historial de actividad por proceso.
- Búsqueda por programa, PID, comando o usuario. Seleccioná una fila para abrir los detalles y presioná Esc para volver.
- Gráficas de uso e historial local.
- Historial persistido en SQLite.

Las barras de la lista comparan cada proceso con el mayor consumo de su columna entre los resultados. Los porcentajes indican la proporción de la capacidad total del equipo.

## Requisitos para compilar

- Rust 1.95 o posterior y Cargo (edición 2024).
- Dependencias gráficas de egui: OpenGL, X11 o Wayland.

## Compilar y ejecutar

```sh
cargo run --release
```

La base SQLite se guarda en `~/.local/share/sys-dashboard/database.sqlite` (o en el directorio de datos local equivalente del sistema).

## Arch Linux

El paquete `PKGBUILD` compila e instala el ejecutable Rust directamente, sin Node.js ni Electron.
