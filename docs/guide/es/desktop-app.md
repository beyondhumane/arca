---
description: Un explorador de archivos que abre los comprimidos en el mismo sitio, con paneles, vista previa, dispositivos y un clic derecho para comprimir o extraer.
group: Escritorio
order: 8
keywords: interfaz gráfica ventana arca-gui escritorio aplicación explorador paneles vista previa dispositivos accesibilidad gui window desktop app egui file explorer panes preview devices accessibility nvda narrator
---

# El espacio de trabajo de escritorio

[English](../desktop-app.md) | **Español**

`arca-gui` es un explorador de archivos y un archivador en la misma ventana. Arranca en la carpeta donde lo dejaste, muestra el disco como cualquier explorador y abre un archivo comprimido en el mismo sitio al hacer doble clic, con los mismos paneles, filtros, vista previa y menús contextuales. La banda superior reúne el historial, la ruta (haz clic en su parte vacía, en el lápiz o pulsa **Ctrl+L** para escribirla), el filtro, el menú **Vista**, la búsqueda (**Ctrl+K**), los ajustes y el menú **Más**.

## Explorar el disco

La barra lateral enumera **Lugares** (la carpeta personal y las carpetas de usuario habituales), las carpetas **Fijadas**, los **Dispositivos** y los archivos **Recientes**. Los dispositivos salen de la lista de volúmenes del sistema: unidades extraíbles, volúmenes montados bajo `/media`, `/run/media` o `/mnt`, y volúmenes con sistema de archivos que aún no están montados; en Windows, las letras de unidad. Un clic sobre un volumen sin montar lo monta primero. Con clic derecho sobre un volumen tienes **Montar** o **Desmontar**, **Formatear…** (tras un aviso; ext4, exFAT, FAT o NTFS, con etiqueta opcional) y **Poner etiqueta…**; en Linux pasan por UDisks, así que el escritorio puede pedirte la contraseña. **Más > Vista > Mostrar archivos ocultos** alterna los archivos ocultos.

Clic derecho sobre un archivo o carpeta para el menú completo: **Nueva carpeta con la selección**, **Abrir**, **Abrir con** (las aplicaciones que aceptan ese tipo), **Vista rápida**, **Cortar**, **Copiar**, **Pegar**, **Duplicar**, **Renombrar**, **Mover a…**, **Copiar a…**, **Comprimir**, **Copiar ruta**, **Copiar nombre**, **Seleccionar todo**, **Nueva carpeta**, **Fijar en la barra lateral**, **Propiedades**, **Mover a la papelera** (**Supr**) y **Eliminar permanentemente** (**Mayús+Supr**, con confirmación). Arrastra filas sobre una carpeta o sobre otro panel para moverlas.

Hacer doble clic en un archivo comprimido (`.zip`, `.7z`, `.tar`, `.tar.gz`, `.gz`, `.tar.xz`, `.xz`, `.tar.bz2`, `.bz2`, `.tar.zst`, `.zst`, `.rar`, `.iso`, los contenedores ZIP y los [demás formatos de solo lectura](more-formats.md)) lo abre en el mismo sitio. Dentro, el menú ofrece **Extraer selección**, **Extraer aquí**, **Extraer todo** y **Comprobar**, además de **Renombrar**, **Eliminar**, **Nueva carpeta** y **Pegar** en un ZIP, un TAR (sin comprimir, `.tar.gz`, `.tar.xz`, `.tar.bz2` o `.tar.zst`) o un 7z; la contraseña se pide cuando el archivo la necesita. **Arriba** o **Retroceso** en la raíz, o **Cerrar archivo**, vuelven a la carpeta con el cursor sobre el archivo. Los demás archivos se abren con la aplicación del sistema.

## Paneles, detalles y barra lateral

La vista **Paneles** (la predeterminada) pone una carpeta en cada panel vertical. Cada panel tiene su propia cabecera con **Recargar**, **Subir**, **Ordenar**, **Filtrar** y **Cerrar**, y su propio cursor, selección, desplazamiento, filtro y orden. Tres ajustes en **Ajustes > Vistas** (también en el menú **Vista**) deciden cómo se comportan:

- **Abrir las carpetas en el panel de al lado** (`next_pane`, desactivado por defecto): activado, seleccionar una carpeta la abre en el panel de la derecha y los antecesores quedan a la izquierda, al estilo de columnas Miller; desactivado, cada panel navega por su cuenta y **Abrir en un panel nuevo** del menú contextual añade uno.
- **Asomarse a las carpetas al pasar el ratón** (`folder_peek`, desactivado por defecto): dejar el puntero sobre una fila de carpeta muestra una tarjeta con sus primeras entradas sin abrirla.
- **El foco sigue al puntero** (`pointer_focus`, activado por defecto): el panel bajo el puntero es el activo, de modo que la barra de ruta, el filtro, los atajos y las acciones actúan sobre él, sin clic y sin mover los paneles. Cualquier tecla pasa el mando al teclado hasta que el puntero vuelve a moverse; **Tab**, **Mayús+Tab**, **←** y **→** recorren los paneles. La fila de paneles solo se desplaza cuando la navegación abre un panel fuera de la vista, con su barra de desplazamiento o con **Mayús+rueda**.

**Detalles** es una tabla ordenable; clic derecho en su cabecera para elegir las columnas. **Lista plana** enumera todo lo que hay bajo la carpeta actual sin jerarquía. El **Filtro** (**Ctrl+F**) pertenece al panel en Paneles y a toda la lista en Detalles.

El botón de la barra lateral la muestra u oculta; cuando la ventana deja poco sitio para las carpetas de al lado, la barra se reduce sola a una columna de iconos y vuelve cuando hay espacio. Arrastra los divisores para ajustar la barra lateral, los paneles y la vista previa; todos los anchos se recuerdan.

**Ajustes > Apariencia > Iconos de archivo** (`file_icons`) elige entre el icono que muestra el sistema para cada tipo de archivo y los dibujos propios de Arca. **Sistema** es el valor predeterminado en Windows; en macOS y Linux lo es **Arca** hasta que los iconos del sistema se hayan probado en escritorios reales. En Linux, Arca sigue el tema de iconos freedesktop configurado en GNOME o KDE.

## Pestañas

Una ventana puede tener varias carpetas y archivos abiertos en pestañas, como el Explorador de Windows 11. **Ctrl+T** o **Más > Nueva pestaña** abre una en la carpeta actual, o en la que contiene el archivo abierto; **Abrir en una pestaña nueva**, en el menú de una carpeta o de un archivo comprimido, la abre ahí. La fila de pestañas aparece en cuanto hay más de una. Cada pestaña conserva sus paneles, selección, filtro e historial; volver a una no vuelve a leer el archivo, salvo que haya cambiado en el disco mientras tanto. **Ctrl+Tab**, **Ctrl+Mayús+Tab** y **Ctrl+1**…**Ctrl+9** cambian de pestaña; **Ctrl+W**, el botón de cerrar o el clic central la cierran; arrastrarla la cambia de sitio. Mientras se lee un archivo, se pide una contraseña o se muestra una operación, la pestaña no se puede cambiar.

## Selección y acciones

- Un clic selecciona, **Ctrl+clic** alterna, **Mayús+clic** selecciona un rango, **Espacio** alterna la fila del cursor y **Ctrl+A** selecciona las filas visibles del panel activo.
- **Comprimir** abre el cuadro de compresión: nombre del archivo con extensión automática, carpeta de destino, formato (ZIP, TAR, TAR.GZ, GZ, TAR.XZ, 7z, XZ, TAR.BZ2, BZ2, TAR.ZST, ZST o RAR), método, un deslizador de nivel 0–9, contraseña AES-256 opcional (con nombres ocultos en 7z), un tamaño de volumen para dividir el archivo en partes (ninguno, 100 MB, 700 MB, 4 GB para FAT32 o uno propio, donde un número solo son MB; no en RAR; véase [dividir en partes](creating-archives.md#dividir-en-partes)) y la lista de lo que entra. Abrir cualquier parte de un conjunto dividido, `.001` o posterior, muestra el archivo entero, de solo lectura.
- **Extraer…** (**Ctrl+E**) pregunta dónde; **Extraer aquí** (**Alt+W**) descomprime junto al archivo.
- **Propiedades** muestra tamaño, fechas, tipo, permisos y el contenido de una carpeta.
- **Sumas de comprobación** (menú de la fila) calcula CRC32, SHA-1 y SHA-256 de los ficheros elegidos en el disco, carpetas incluidas, o de las entradas elegidas dentro del archivo abierto, todas si no hay ninguna elegida; las entradas se leen directamente del archivo y nunca se escriben en disco. Se ejecuta en **Operaciones** con progreso, pausa y cancelación, y el resultado se abre en un cuadro: elige el algoritmo y **Copiar** deja las líneas en el portapapeles en el formato de `sha256sum`, listas para `arca hash --check` o `sha256sum -c`. Un fichero que no se puede leer muestra su error en su fila, mientras que una carpeta que no se puede listar detiene la tarea; en TAR, 7z y RAR una entrada dañada detiene toda la pasada, porque cada entrada se decodifica a partir del flujo anterior.
- **Comparar con un archivo…** y **Comparar con una carpeta…** (menú de la fila) comparan el archivo abierto con otro archivo o con una carpeta que eliges. En el disco hacen lo mismo con el elemento elegido, y con dos elementos elegidos los comparan entre sí. La comparación se ejecuta en **Operaciones** con progreso, pausa y cancelación, y lee las entradas directamente de los archivos, como [`arca diff`](cli-reference.md#diff). El resultado se abre en un cuadro: fíltralo por **Todas**, **Solo en el primero**, **Solo en el segundo** o **Cambiadas**, y **Copiar** deja en el portapapeles las líneas que se ven, en el formato de `arca diff`. La contraseña del archivo abierto se prueba también en el otro lado; un archivo que necesita otra hace fallar la tarea con el error de contraseña.
- **Más** incluye herramientas de selección, cambio de contraseña, comprobación, ajustes, la lista de atajos, la [prueba de rendimiento](#prueba-de-rendimiento) y **Buscar actualizaciones**; una versión nueva abre un cuadro con sus notas y se instala desde la propia aplicación.

## Vista previa integrada

El panel derecho (**F3**) sigue al cursor: una cabecera con el icono del tipo, el nombre, el tamaño, la fecha y el tipo MIME, y botones para abrir el archivo con la aplicación del sistema, cambiar entre **Texto**, **Hex** e **Imagen**, ajustar las líneas y cerrar. El texto lleva números de línea y resaltado de sintaxis para shell, Rust, lenguajes tipo C, Python, JavaScript y TypeScript, JSON, TOML, YAML, INI, HTML y XML, CSS y Markdown; solo se maquetan las líneas visibles, así que los archivos grandes siguen fluidos. Hex muestra los desplazamientos en el margen y las imágenes se ajustan al panel. Los estados de carga, contraseña y error se muestran en el sitio; las contraseñas y el contenido de la vista previa nunca se escriben en los ajustes.

## Contraseñas

El diálogo admite contraseñas ZIP y 7z y permite **Ocultar nombres** en 7z.
Las cabeceras 7z ocultas piden la contraseña antes de listar. Los datos se validan
en segundo plano antes de extraer, probar, previsualizar o abrir; reintentar retoma
esa acción y cancelar deja el destino intacto. **Quitar contraseña** y
**Establecer contraseña…** solo se aplican a ZIP, nunca a un 7z existente. Añadir,
borrar o renombrar entradas de un 7z cifrado pide antes su contraseña si la
ventana aún no la tiene; el archivo reescrito conserva esa contraseña y vuelve a
ocultar los nombres si estaban ocultos.

**Ajustes > Contraseñas** guarda contraseñas para más adelante, cada una con una
etiqueta y una máscara (`*.zip`, `copia-*.7z`, una carpeta o ninguna para todos
los archivos). Las que tienen **Probar sin preguntar** activado se prueban antes
de que aparezca la ventana de contraseña, empezando por la máscara más
específica; las demás se ofrecen en la ventana como botones **Usar …**. La
ventana tiene además **Guardar esta contraseña**, que guarda lo que escribes en
cuanto ha abierto el archivo. Sin contraseña maestra, las guardadas duran hasta
que se cierra Arca; con ella, se escriben cifradas junto a los ajustes y el
almacén se bloquea tras 10 minutos sin uso. Si está bloqueado, la ventana de
contraseña puede desbloquearlo ahí mismo. Los detalles están en
[contraseñas guardadas](encryption.md).

## RAR

**Crear** ofrece RAR junto a ZIP y 7z y escribe un archivo RAR5 nuevo con el
nivel elegido. Con RAR seleccionado el diálogo muestra el compresor RAR fijo en
lugar del selector de códec ZIP y, con él, el campo de contraseña, **Ocultar nombres**,
una tarjeta **Opciones de RAR** con **Archivo sólido** y **Registro de
recuperación** (un porcentaje, un 3 % para empezar) y **Dividir en volúmenes**,
que en RAR escribe un conjunto de volúmenes `nombre.part1.rar`,
`nombre.part2.rar`… de al menos 64 KiB cada uno. Cuando el conjunto está
escrito, la ventana abre su primer volumen. Un nombre de
salida ya ocupado se rechaza antes de escribir nada, con un mensaje para elegir
otro nombre; no se ofrece Reemplazar porque la creación de RAR nunca sustituye
un fichero. El archivo nuevo se abre de solo lectura como cualquier
otro RAR, y Añadir, Borrar, Renombrar y contraseña siguen desactivados para él.
No se puede crear CBR. Consulta [RAR](rar.md#crear-archivos-rar5).

## 7z

Crea 7z con LZMA2, LZMA, PPMd, BZip2, Deflate o Store, elegido en Método en el
cuadro de comprimir (al pasar el ratón explica cuándo conviene cada uno), en
bloques sólidos con el filtro que pide cada programa o fichero WAV; LZMA2 usa
tantos núcleos como quepan en 2 GiB. Editar conserva el método de cada bloque.
Consulta [Crear archivos](creating-archives.md#7z); la extracción descomprime con uno. Las entradas seleccionadas de archivos sólidos comparten un
decodificador por bloque y pasada, sin reabrirlo por cada entrada. La vista previa,
abrir, Copiar y Extraer usan la misma ruta de lectura validada. Consulta
[Cifrado](encryption.md) y los [límites de recursos](architecture.md#7z-boundaries).

## XZ y TAR.XZ

El diálogo de crear ofrece TAR.XZ y XZ con LZMA2 y los niveles de siempre. XZ
admite un único fichero; con una carpeta o varios ficheros el diálogo pide
TAR.XZ. Un `.xz` suelto se abre como una lista con una entrada que se llama como
el archivo sin `.xz`. Probar, la vista previa, Copiar y Extraer leen el flujo
hasta el final y lo comprueban, y una creación detenida o fallida no deja un
archivo a medias.

TAR.GZ y GZ, TAR.BZ2, BZ2, TAR.ZST y ZST funcionan igual, con Deflate, bzip2 y
Zstandard como método fijo. Un `.gz` o un `.bz2` suelto muestra un tamaño de 0,
porque gzip solo guarda el del último miembro, módulo 4 GiB, y bzip2 no lo guarda.

## Límites por formato

Añadir, borrar, renombrar, mover y crear carpetas funciona en ZIP, TAR, TAR.GZ,
TAR.XZ, TAR.BZ2, TAR.ZST y 7z; cambiar la contraseña es exclusivo de ZIP. RAR se
puede crear, pero no modificar después, y los ISO, los contenedores ZIP y los
ficheros GZ, XZ, BZ2 y ZST sueltos nunca se modifican.

Cada cambio escribe un archivo nuevo junto al antiguo y lo vuelve a leer entero
antes de que ocupe su lugar, así que detenerlo a medias o un fallo dejan el
archivo como estaba, y **Deshacer** recupera la versión anterior. Un TAR se copia
entrada a entrada con sus cabeceras tal cual (propietario, permisos, fechas,
enlaces y registros pax), y las renombradas solo cambian el nombre; después se
vuelve a comprimir con su propio códec: con el nivel elegido para los archivos
nuevos cuando se añaden ficheros, y con el nivel 6 en los demás casos. Un enlace
duro sigue a la entrada a la que apunta cuando esta se renombra, y se rechaza
borrar o sustituir una entrada a la que todavía apunta un enlace duro. La entrada `./` que
algunas herramientas ponen al principio de un TAR no se conserva. Un 7z se
descomprime y se vuelve a comprimir bloque a bloque, conservando el nombre, las
fechas y los atributos de cada entrada, las carpetas vacías y los ficheros
vacíos; un bloque almacenado sigue almacenado. La memoria se queda en un
decodificador y un codificador por grande que sea un bloque sólido, pero el
tiempo es el de descomprimir y comprimir el archivo entero, y el de volver a
leerlo.

Arrastrar ficheros virtuales fuera de un 7z está
desactivado para no descodificar repetidamente bloques sólidos: usa Copiar o
Extraer. El portapapeles de ficheros depende de la plataforma.

## Prueba de rendimiento

**Más > Prueba de rendimiento…** abre la misma prueba que [`arca bench --codecs`](benchmarks.md#mide-tu-propia-máquina): cada códec con el que Arca escribe, sobre datos generados en memoria, con un hilo y con los hilos elegidos arriba (todos los núcleos por defecto). **Iniciar** la ejecuta en segundo plano y la tabla se va llenando a medida que se mide cada códec, con una barra para el progreso; **Detener**, **Cerrar**, Escape o salir de la aplicación la detienen entre pasadas. Al terminar la ventana muestra la puntuación, y **Copiar** deja en el portapapeles el mismo texto que imprime la línea de comandos, terminado con la orden que lo reproduce. La prueba usa los valores predeterminados de la orden: 16 MiB y 1 segundo por medición.

## Comentarios y reparación

**Más > Comentario…** abre el comentario del archivo en un editor de varias
líneas; en un ZIP se puede cambiar, o vaciar para quitarlo, y en un RAR se
muestra solo para leerlo. **Comentario…** en el menú de una entrada de un ZIP
hace lo mismo con esa entrada, y una entrada con comentario lo muestra como
ayuda emergente sobre su fila. Guardar reescribe el archivo como cualquier otro
cambio: cada entrada se copia sin cambios, así que no hace falta la contraseña
ni para las entradas cifradas, el archivo nuevo se vuelve a leer antes de
ocupar el lugar del antiguo y **Deshacer** devuelve la versión anterior. Solo se
pueden cambiar los comentarios de un ZIP; un 7z no tiene, y los que un TAR
guarda en registros pax solo los muestra [`arca comment`](cli-reference.md#comment).

**Reparar…**, en el menú de un ZIP, TAR, 7z o RAR del disco y en **Más** para
el archivo abierto, ejecuta [`arca repair`](cli-reference.md#repair) como una
tarea en **Operaciones**: así se rescata un ZIP que ha perdido su directorio,
aunque no se pueda abrir directamente. El archivo dañado solo se lee; el
resultado va a un archivo nuevo a su lado, `nombre (reparado).zip`, que se
vuelve a leer antes de tomar ese nombre. Al terminar, un cuadro dice cuántas
entradas se recuperaron y cuántas se perdieron, y ofrece abrir la copia
reparada. Un RAR solo se puede reparar con un registro de recuperación con el
que se haya creado; si ese registro no encuentra nada mal, no se escribe nada.

## Operaciones y teclado

Cada operación (extraer, probar, comprimir, añadir, borrar, renombrar, cambiar contraseña, copiar) es una fila del panel **Operaciones**, que flota sobre la esquina inferior derecha del espacio de trabajo y se puede ocultar y reabrir desde el botón del pie que las cuenta. Cada fila muestra su progreso, tiempo transcurrido y restante, pausar/seguir y cancelar; las filas terminadas conservan su resultado hasta que se quitan. Pausar y cancelar también actúan dentro de una sola entrada grande: una extracción cancelada borra el fichero que estaba escribiendo y conserva los que ya había terminado.

Las operaciones corren a la vez cuando tocan ficheros distintos. Las reescrituras del mismo archivo se esperan entre sí en el orden en que se pidieron, y una reescritura espera también a cualquier extracción o prueba de ese archivo que ya esté en marcha. Mientras se reescribe el archivo abierto su listado es de solo lectura; extraer, probar o comprimir deja la ventana libre para seguir navegando y lanzar más trabajo. Las preguntas de sobrescritura indican a qué operación pertenecen. Las operaciones puntuales del Explorador muestran el mismo panel como ventana completa y conservan su comportamiento al terminar.

El pie muestra directorio activo, cantidades visibles y seleccionadas, estado y ayuda **F1**. Tabulador llega a navegación, barra lateral, explorador, controles de vista previa y pie. Los campos conservan sus teclas de edición; los diálogos devuelven el foco al cerrarse. Los controles exponen etiquetas AccessKit e indicadores de foco y selección.

Consulta [Atajos de teclado](keyboard-shortcuts.md).
