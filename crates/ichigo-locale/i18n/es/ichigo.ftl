# Ichigo interface strings: Spanish

## metadata
language-name = Español
manifest-language = es
play-language = es
play-country = ES
wine-locale = es_ES.UTF-8

## nav
nav-games = Juegos
nav-store = Tienda
nav-runners = Runners

## menu
menu-preferences = Preferencias
menu-main = Menú principal
menu-open-folder = Abrir carpeta del launcher
menu-close-launcher = Cerrar Ichigo

## preferences
preferences-appearance = Apariencia
preferences-theme-system = Sistema
preferences-theme-light = Claro
preferences-theme-dark = Oscuro
preferences-language-title = Idioma
preferences-language-system = Sistema
preferences-language-subtitle = El cambio de idioma se aplica al reiniciar Ichigo.
preferences-launcher = Launcher
preferences-behavior-hide = Ocultar el launcher
preferences-behavior-title = Comportamiento del launcher al ejecutar un juego
preferences-behavior-subtitle = Elige qué debe hacer Ichigo cuando se inicia un juego.
preferences-behavior-keep-open = Mantenerlo abierto
preferences-behavior-close = Cerrar
preferences-animated-background-title = Usar fondo animado para los juegos
preferences-animated-background-subtitle = Usa el fondo animado oficial cuando el juego lo proporciona.
preferences-restore-game-title = Reabrir el último juego al iniciar
preferences-restore-game-subtitle = Empieza en la página del juego que estabas viendo la última vez en lugar de la lista de juegos.
preferences-downloads = Descargas
preferences-quit-confirm-title = Confirmar antes de cerrar durante descargas
preferences-quit-confirm-subtitle = Pregunta antes de cerrar Ichigo mientras se instala, actualiza o repara un juego.
preferences-pause-on-launch-title = Pausar descargas mientras juegas
preferences-pause-on-launch-subtitle = Pausa las descargas en curso al iniciar un juego para que no compitan con él por ancho de banda y disco. Reanúdalas desde la página del juego.
preferences-runners = Runners
preferences-runners-description = Elige cómo guarda el launcher los runners y sus prefixes. Un prefix es la carpeta donde Wine guarda el entorno de Windows del juego.
preferences-screenshots = Capturas de pantalla
preferences-screenshots-enabled-title = Hacer capturas con una tecla
preferences-screenshots-enabled-subtitle = Mientras juegas, al pulsar la tecla de captura se guarda una imagen del juego.
preferences-screenshots-folder-title = Carpeta de capturas
preferences-screenshots-folder-subtitle = Cada juego tiene su propia carpeta dentro. Las carpetas se crean al hacer la primera captura. Déjalo vacío para usar la predeterminada.
preferences-screenshots-folder-relative = Escribe una ruta completa, que empiece por /. Mientras tanto se usa la carpeta predeterminada.
preferences-screenshots-folder-choose = Elegir la carpeta de capturas
preferences-screenshots-key-title = Tecla de captura
preferences-screenshots-key-subtitle = Haz clic en el botón y pulsa la tecla que quieras (puedes mantener Ctrl, Alt, Mayús o Super). Esc cancela.
preferences-screenshots-key-waiting = Pulsa una tecla…
screenshot-shortcut-description = Hacer una captura de pantalla del juego
screenshot-saved = Captura guardada
screenshot-failed = No se pudo guardar la captura
preferences-screenshots-key-active = Activa en tu escritorio: { $trigger }
preferences-screenshots-key-unavailable = Tu escritorio no aceptó el atajo, así que la tecla solo funciona mientras puedas alcanzarla desde el lanzador.

preferences-rolling-runners-title = Runners actualizables
preferences-rolling-runners-subtitle = Mantiene un único runner de cada tipo con un único prefix que pasa a cada nueva versión. Los runners anteriores se eliminan al actualizar.
preferences-runner-modes-title = ¿Qué modo debería usar?
preferences-runner-modes-subtitle = Ventajas e inconvenientes de cada enfoque
preferences-runner-mode-versioned-title = Prefixes por versión
preferences-runner-mode-versioned-body =
    Ventajas
    • Cada versión del runner tiene su propio prefix independiente, así que un runner nuevo nunca puede romper un juego que funciona con el anterior.
    • Puedes conservar varios runners y volver a uno anterior cuando quieras.
    • Un problema en un prefix nunca afecta a los demás.
    Inconvenientes
    • Cada runner nuevo crea un prefix nuevo: sus ajustes y la caché de shaders empiezan de cero y ocupa más espacio en disco.
    • Los runners y prefixes antiguos se acumulan hasta que los eliminas a mano.
preferences-runner-mode-rolling-title = Runners actualizables
preferences-runner-mode-rolling-body =
    Ventajas
    • El mismo prefix pasa a cada nueva versión, así que las últimas funciones y correcciones del runner están disponibles sin configurar prefixes nuevos.
    • Solo se conserva un runner de cada tipo (un DWProton, un Proton Wineland...), lo que ahorra espacio y mantiene la lista ordenada.
    • Los ajustes del prefix y la caché de shaders se conservan entre actualizaciones.
    Inconvenientes
    • Un prefix actualizado por un runner más nuevo no puede volver a uno anterior, así que una actualización que no le sienta bien a un juego no se puede deshacer.
    • Los runners anteriores se eliminan en cada actualización, así que no queda una versión antigua a la que recurrir.
    • Un prefix actualizado muchas veces puede acumular problemas. Si ocurre, recréalo desde los ajustes del juego.
rolling-confirm-heading = ¿Usar runners actualizables?
rolling-confirm-body =
    Solo se conservará el runner más reciente de cada tipo. Cuando salga una versión nueva, la página del juego ofrecerá actualizarlo: se descarga el runner nuevo, se selecciona para tus juegos y se eliminan todos los runners anteriores de ese tipo.
    
    Cada tipo de runner usa un único prefix (por ejemplo dwproton-rolling) que se crea la primera vez que inicias un juego y que pasa de una versión a otra con las actualizaciones. Un prefix actualizado por un runner más nuevo no puede volver a uno anterior.
    
    Los prefixes y runners existentes no se tocan hasta que actualices. Cada modo conserva sus propios prefixes, así que puedes volver atrás cuando quieras.
rolling-confirm-enable = Usar runners actualizables
quit-confirm-heading = ¿Cerrar Ichigo?
quit-confirm-body = Hay una descarga en curso. Se pausará y podrás reanudarla la próxima vez.
quit-confirm-patching-heading = ¿Cerrar mientras se aplican parches?
quit-confirm-patching-body = Se están aplicando parches a los archivos del juego y este paso no se puede pausar. Si cierras ahora, la actualización se interrumpe: el juego no se podrá jugar hasta que vuelvas a iniciarla, y continuará desde donde se quedó.
quit-confirm-close = Cerrar

## common
common-cancel = Cancelar
common-remove = Eliminar
common-add = Añadir
common-default = Predeterminada
common-close = Cerrar
common-confirm = Confirmar

## library
library-count = { $count ->
    [one] { $count } juego en tu biblioteca
   *[other] { $count } juegos en tu biblioteca
}
library-filtered-count = { $count } de { $total } juegos en tu biblioteca
library-back = Volver a la biblioteca
library-remove = Quitar de la biblioteca
library-remove-confirm-title = ¿Quitar el juego de la biblioteca?
library-remove-confirm-detail = La carpeta del juego no está vacía. Se eliminará todo su contenido.
library-remove-error = No se pudo eliminar la carpeta del juego

## sorting
sort-a-z = Ordenado de A a Z. Pulsa para ordenar de Z a A
sort-z-a = Ordenado de Z a A. Pulsa para ordenar de A a Z

## store
store-add-to-library = Añadir a la biblioteca
store-title = Descubrir juegos
store-subtitle = Un catálogo creciente de juegos listos para añadir a tu biblioteca.
store-back = Volver a la tienda

## game
game-about = Sobre este juego
game-developer = Desarrollador
game-publisher = Distribuidor
game-tags = Etiquetas
game-play = Jugar
game-install = Instalar
game-pause = Pausar
game-resume = Reanudar
game-running = En ejecución
game-starting = Iniciando…
game-launch = Iniciar juego
game-action-tooltip = Iniciar, instalar o reanudar el juego
game-running-tooltip = El juego se está ejecutando
game-pause-download = Pausar descarga
game-resume-download = Reanudar descarga
game-pause-update = Pausar actualización
game-resume-update = Reanudar actualización
game-applying = Aplicando
game-applying-tooltip = Se están aplicando parches a los archivos del juego. Este paso no se puede pausar.
game-pausing = Pausando…
game-pausing-tooltip = Esperando a que la descarga se detenga de forma segura
game-preload-tooltip = Predescargar la actualización del juego
game-preparing-preload = Preparando la predescarga…
game-update = Actualizar juego
game-update-runner = Actualizar runner
game-update-runner-tooltip = Descargar { $version } y eliminar los runners anteriores de { $provider }
game-update-runner-generic-tooltip = Descargar el runner más reciente y eliminar los anteriores
game-cancel-runner-update = Cancelar
game-cancel-runner-update-tooltip = Cancelar la actualización del runner
game-error-runner-update = No se pudo actualizar el runner
game-error-runner-update-running = Hay un juego en ejecución que podría estar usando el runner. Ciérralo e inténtalo de nuevo.
game-settings-tooltip = Ajustes del juego
game-error-download = No se pudo completar la descarga del juego
game-error-launch = No se pudo iniciar el juego
game-error-update = No se pudo actualizar el juego
game-error-runners = No se pudieron inicializar los runners
game-resuming = Reanudando…
game-preparing = Preparando…
game-preparing-update = Preparando actualización…

## progress
progress-paused = Pausado
progress-patching = Aplicando parches
progress-verifying = Verificando
progress-downloading = Descargando
progress-installing = Instalando
progress-validating = Validando
progress-finishing = Finalizando
progress-preparing = Preparando

## settings
settings-title = Ajustes del juego
settings-runtime = Runtime
settings-gamemode-title = Activar Feral GameMode
settings-gamemode-subtitle = Aplica temporalmente optimizaciones de rendimiento del sistema mientras el juego está en ejecución
settings-dxvk-hud-title = HUD de DXVK
settings-dxvk-hud-subtitle = Elige qué información de rendimiento de DXVK se muestra en el juego
settings-dxvk-hud-none = Ninguno
settings-dxvk-hud-fps = FPS
settings-dxvk-hud-fps-frametime = FPS + Frametime
settings-dxvk-hud-fps-frametime-gpu = FPS + Frametime + GPU
settings-dxvk-hud-full = Completo
settings-fsr-title = FSR (AMD FidelityFX Super Resolution)
settings-fsr-subtitle = Reescala el juego cuando se ejecuta a menor resolución que tu pantalla (requiere un runner con el fullscreen hack de Wine, como Proton-GE)
settings-fsr-quality-title = Calidad de FSR
settings-fsr-quality-subtitle = Preajuste que usa el reescalador
settings-fsr-ultra = Ultra calidad
settings-fsr-quality = Calidad
settings-fsr-balanced = Balanceado (por defecto)
settings-fsr-performance = Rendimiento
settings-sync-title = Sincronización de Wine
settings-sync-subtitle = NTSync se usa por defecto si tu sistema lo soporta; si no, FSync. La sincronización elegida y la que el juego usa realmente se guardan en el registro del juego
settings-sync-ntsync = NTSync
settings-sync-fsync = FSync
settings-sync-esync = ESync
settings-sync-none = Ninguno
settings-gamescope-title = Gamescope
settings-gamescope-subtitle = Ejecuta el juego dentro de gamescope
settings-gamescope-missing-sandbox = No disponible dentro del sandbox de Flatpak. Instala la extensión (flatpak install flathub org.freedesktop.Platform.VulkanLayer.gamescope)
mangohud-missing-sandbox = MangoHud está en el prefijo de comando pero no está disponible dentro del sandbox de Flatpak. Instala la extensión (flatpak install flathub org.freedesktop.Platform.VulkanLayer.MangoHud) o quítalo del prefijo de comando
launch-ticket-program-missing = Falta el archivo del juego "{ $file }", así que no se puede iniciar. Repara o actualiza el juego y vuelve a intentarlo
launch-prefix-program-missing = El prefijo de comando empieza por "{ $program }", pero ese programa no se encontró donde se ejecuta el juego. Revisa el nombre, instálalo o quítalo del prefijo de comando
settings-gamescope-configure = Ajustes de gamescope
settings-wayland-title = Usar Wayland en lugar de XWayland
settings-wayland-subtitle = Ejecuta Proton con su controlador nativo de Wayland (PROTON_ENABLE_WAYLAND=1). Experimental: algunos runners o juegos pueden no funcionar con esta opción
settings-wayland-runner-default = { $runner } ya usa Wayland por defecto, así que esta opción no es necesaria
settings-wayland-gamescope = Gamescope está activado: esta opción solo se aplica si "--expose-wayland" está en sus argumentos extra; si no, se usa XWayland
settings-wayland-missing-sandbox = El socket de Wayland no está disponible dentro del sandbox de Flatpak. Concede el permiso (flatpak override --user --socket=wayland io.github.FragolaTeam.Ichigo, o "Wayland windowing system" en Flatseal), reinicia el launcher y comprueba que estás en una sesión de Wayland
gamescope-title = Ajustes de gamescope
gamescope-display-group = Pantalla
gamescope-auto-hint = 0 = automático
gamescope-width = Ancho de salida
gamescope-height = Alto de salida
gamescope-game-width = Ancho del juego
gamescope-game-height = Alto del juego
gamescope-fps = Límite de FPS
gamescope-fps-unfocused = Límite de FPS sin foco
gamescope-mode-title = Modo de ventana
gamescope-mode-fullscreen = Pantalla completa
gamescope-mode-borderless = Sin bordes
gamescope-mode-windowed = En ventana
gamescope-scaling-group = Reescalado
gamescope-filter-title = Filtro de reescalado
gamescope-filter-default = Por defecto
gamescope-filter-fsr = FSR
gamescope-filter-nis = NIS
gamescope-filter-linear = Lineal
gamescope-filter-nearest = Vecino más cercano
gamescope-sharpness = Nitidez
gamescope-sharpness-subtitle = De 0 (más nítido) a 20 (más suave). Lo usan FSR y NIS
gamescope-integer = Escalado entero
gamescope-integer-subtitle = Escala solo por números enteros, manteniendo los píxeles nítidos
gamescope-misc-group = Otros
gamescope-hdr = HDR
gamescope-grab = Forzar captura del cursor
gamescope-extra = Argumentos adicionales
gamescope-extra-placeholder = p. ej. --mangoapp
settings-fps-title = Activar desbloqueador de FPS
settings-fps-subtitle = Desbloquea el límite de FPS del juego
settings-fps-vsync-title = VSync
settings-fps-vsync-subtitle = Usa la frecuencia de refresco del monitor. Desactívalo para elegir los FPS
settings-fps-target-title = FPS objetivo
settings-fps-target-subtitle = Aplicado por el desbloqueador de FPS al iniciar el juego
settings-fps-custom = Personalizado
settings-fps-custom-title = FPS personalizados
settings-fps-custom-subtitle = Tasa de fotogramas exacta que se aplica en lugar de un preset
settings-fps-refresh-title = Retardo de refresco (ms)
settings-fps-refresh-subtitle = Cada cuánto vuelve a aplicar el desbloqueador el valor de FPS mientras el juego está abierto
settings-fps-init-title = Retardo inicial (ms)
settings-fps-init-subtitle = Cuánto espera el desbloqueador tras iniciar el juego antes de buscar su ajuste de FPS
settings-compatibility = Compatibilidad
settings-runner = Runner
settings-remake-prefix-title = Rehacer prefijo
settings-remake-prefix-subtitle = Recrea el prefijo del runner seleccionado
settings-remake-prefix-button = Rehacer
settings-installation = Instalación
settings-location-title = Ubicación del juego
settings-location-choose = Elegir carpeta
settings-location-dialog = Elegir ubicación del juego
settings-repair-title = Reparar juego
settings-repair-subtitle = Verifica los archivos instalados y vuelve a descargar los datos dañados o ausentes
settings-repair-running = Reparando…
settings-repair-done = Reparación completada
settings-repair-done-detail = Los archivos del juego se han verificado y reparado correctamente.
settings-repair-failed = La reparación ha fallado
settings-env-title = Variables de entorno
settings-env-add = Añadir variable de entorno
settings-env-value = Valor
settings-env-variable = Variable
settings-env-remove = Eliminar variable

## status
status-fetching-manifest = Obteniendo el manifiesto del juego…
status-fetching-repair-manifest = Obteniendo el manifiesto de reparación…
status-fetching-preload-manifest = Obteniendo la predescarga…
status-installing = Instalando { $name } ({ $current }/{ $total })
status-downloading = Descargando { $name } ({ $current }/{ $total })
status-patching = Aplicando parches de { $name } ({ $current }/{ $total })
status-repairing = Reparando { $name } ({ $current }/{ $total })
status-preloading = Predescargando { $name } ({ $current }/{ $total })
runner-update-preparing = Preparando la actualización del runner…
runner-update-downloading = Descargando { $name } · { $done } / { $total } · { $speed }/s
runner-update-downloading-unknown = Descargando { $name } · { $done } · { $speed }/s
runner-update-extracting = Extrayendo { $name }…
runner-update-removing = Eliminando los runners anteriores…
runner-update-cancelling = Cancelando…
runner-update-cancelling-tooltip = Esperando a que se detenga la actualización del runner

## game portal
portal-loading-title = Cargando juegos
portal-loading-body = Obteniendo la lista de juegos del portal de juegos…
portal-error-title = No se pudieron cargar los juegos
portal-error-body = No se pudo acceder al portal de juegos y todavía no hay una copia guardada. Comprueba tu conexión e inténtalo de nuevo. ({ $error })
portal-empty-title = No hay juegos disponibles
portal-empty-body = El portal de juegos no lista ningún juego en este momento.
portal-retry = Reintentar

## runners
runners-title = Runners de compatibilidad
runners-subtitle = Instala y gestiona los runners Wine/Proton utilizados para iniciar tus juegos.
runners-show-all = Mostrar todos
runners-show-all-count = Mostrar todos ({ $count })
runners-cancel = Cancelar descarga

## settings pages and groups
settings-page-general = General
settings-page-runner = Runner
settings-page-graphics = Gráficos
settings-page-performance = Rendimiento
settings-page-advanced = Avanzado
settings-group-performance = GameMode
settings-group-fps = Desbloqueo de FPS
settings-group-graphics = Gráficos
settings-group-upscaling = Escalado
settings-group-gamescope = Gamescope
settings-group-sync = Sincronización
settings-sync-detected = NTSync está disponible en este sistema y se usa por defecto.
settings-sync-not-detected = NTSync no está disponible en este sistema (requiere Linux 6.14+ con el módulo ntsync), por lo que se usa FSync por defecto.

## game settings
settings-launch-group = Lanzamiento
settings-launch-args-title = Argumentos de lanzamiento
settings-launch-args-subtitle = Argumentos extra de línea de comandos que se pasan al ejecutable del juego
settings-launch-args-placeholder = p. ej. -popupwindow
settings-wrapper-title = Prefijo de comando
settings-wrapper-subtitle = Programa que envuelve todo el lanzamiento, como mangohud o taskset -c 0-7. FOO=1 define una variable; %command% marca dónde va el juego
settings-wrapper-placeholder = p. ej. mangohud
settings-dedicated-gpu-title = Usar la GPU dedicada
settings-dedicated-gpu-subtitle = Pide a los portátiles con gráficos híbridos (NVIDIA Optimus, AMD) que rendericen el juego en la GPU dedicada
# Exportar el historial de deseos (juegos con la capacidad wish_history)
settings-wishes-group = Historial de deseos
settings-wishes-description = Los trackers de deseos importan tus tiradas desde un enlace que el juego solo crea después de abrir el { $screen } dentro del juego. Ábrelo primero, espera a que carguen los registros y pulsa Exportar.
settings-wishes-title = Exportar enlace del historial de deseos
settings-wishes-subtitle = Copia al portapapeles el enlace de tu historial
settings-wishes-button = Exportar
settings-wishes-done = Enlace copiado
settings-wishes-done-detail = El enlace de tu { $screen } está en el portapapeles. Pégalo en el cuadro de importación de tu tracker de deseos. Deja de funcionar pasado un tiempo (normalmente un día), así que impórtalo pronto. No lo compartas: quien lo tenga puede leer tu historial.
settings-wishes-open = Abrir en el navegador
settings-wishes-missing = Enlace no encontrado
settings-wishes-missing-detail = El juego todavía no ha guardado el enlace. Inicia { $game }, abre el { $screen } y espera a que carguen los registros. Después pulsa Exportar de nuevo. Si sigue sin aparecer, cierra el juego e inténtalo otra vez.
settings-wishes-not-installed = Juego no encontrado
settings-wishes-not-installed-detail = El juego no está instalado en la carpeta seleccionada. Instálalo (o elige su carpeta), inícialo, abre el historial dentro del juego y pulsa Exportar de nuevo.
settings-wishes-failed = No se pudo leer la caché del juego
settings-maintenance-group = Mantenimiento
settings-open-button = Abrir
settings-open-game-folder-title = Carpeta del juego
settings-open-game-folder-subtitle = Abre la carpeta de instalación en tu gestor de archivos
settings-open-prefix-title = Carpeta del prefijo de Wine
settings-open-prefix-subtitle = Explora el prefijo del runner seleccionado
settings-prefix-missing = El prefijo aún no se ha creado. Se crea la primera vez que juegas
settings-open-logs-title = Registros del juego
settings-open-logs-subtitle = Abre la carpeta con el registro del último lanzamiento de cada juego
settings-shader-cache-title = Limpiar caché de shaders
settings-shader-cache-subtitle = Borra los shaders compilados de este juego. Se regeneran en el siguiente lanzamiento, lo que puede causar pequeños tirones
settings-shader-cache-button = Limpiar
settings-shader-cache-done = Caché de shaders limpiada
settings-shader-cache-done-detail = Se liberaron { $size }.
settings-shader-cache-failed = No se pudo limpiar la caché de shaders
settings-proton-log-title = Registro de depuración de Proton
settings-proton-log-subtitle = Escribe un registro detallado de Wine/Proton junto al prefijo. Útil para informar errores, pero ralentiza un poco el juego
settings-reset-title = Restablecer ajustes del juego
settings-reset-subtitle = Devuelve todos los ajustes de este juego a sus valores por defecto (se conservan los archivos del juego, la carpeta de instalación y el runner)
settings-reset-button = Restablecer
settings-reset-cancel = Cancelar
settings-reset-confirm = ¿Restablecer los ajustes de este juego?
settings-reset-confirm-detail = Todas las opciones, incluidas las variables de entorno personalizadas, vuelven a su valor por defecto.

## details window
details-title = Detalles de la operación
details-info-tooltip = Mostrar detalles de la operación
details-section-overview = Resumen
details-section-steps = Pasos
details-section-speed = Velocidad de red
details-section-patches = Aplicando parches
details-section-log = Actividad
details-row-state = Estado
details-row-operation = Operación
details-row-version = Versión de destino
details-row-job = Trabajo actual
details-row-elapsed = Tiempo transcurrido
details-row-backend = Motor de descarga
details-state-running = En curso
details-state-completed = Completada
details-state-paused = Pausada
details-state-failed = Fallida
details-kind-install = Instalación
details-kind-update = Actualización
details-kind-repair = Reparación
details-kind-preload = Predescarga
details-step-resolving = Obtener información de descarga
details-step-verifying = Verificar archivos disponibles
details-step-downloading = Descargar archivos nuevos
details-step-extracting = Extraer archivos
details-step-patching = Aplicar parches
details-step-finalizing = Finalizar
details-step-pending = Pendiente
details-step-skipped = No necesario
details-stat-current = Actual
details-stat-average = Media
details-stat-peak = Máxima
details-stat-remaining = Restante
details-stat-downloaded = Descargado
details-graph-waiting = Esperando datos de descarga…
details-graph-waiting-patches = Esperando datos de parches…
details-patch-current = Parche
details-patch-size = Tamaño
details-patch-largest = Mayor
details-patch-applied = Aplicados
details-job-none = Sin iniciar
details-log-started-install = Instalación iniciada
details-log-started-update = Actualización iniciada
details-log-started-repair = Reparación iniciada
details-log-started-preload = Predescarga iniciada
details-log-plan = Versión { $version } mediante { $backend }, { $jobs } trabajo(s) de descarga
details-log-job = Iniciado { $name } ({ $current }/{ $total })
details-log-cached = { $name } ya está descargado; se aplica directamente
details-log-step = Paso: { $step }
details-log-completed = Finalizada correctamente
details-log-paused = Pausada por el usuario
details-log-failed = Error: { $error }

## voice packs
voice-packs-heading = Idiomas de voz
voice-packs-body = Elige los paquetes de voz que se descargarán con { $game }. Si desactivas todos, el juego descargará su voz predeterminada la primera vez que se inicie.
## Acceso a la carpeta del juego (qué puede alcanzar el launcher y qué hacer cuando no puede)
location-empty = No hay carpeta de juego configurada. Elige una en los ajustes del juego.
location-not-absolute = "{ $path }" no es una ruta completa. Vuelve a elegir la carpeta en los ajustes del juego.
location-missing = La carpeta del juego "{ $path }" no existe. Si está en un disco que no está montado, móntalo. Si no, vuelve a elegir la carpeta en los ajustes del juego.
location-not-directory = "{ $path }" es un archivo, no una carpeta. Vuelve a elegir la carpeta del juego en los ajustes del juego.
location-denied = Tu usuario no tiene permiso para leer "{ $path }". Arregla los permisos de la carpeta o elige otra en los ajustes del juego.
location-readonly = "{ $path }" es de solo lectura, y el juego y el actualizador necesitan escribir en ella. Móntala en lectura y escritura o elige otra carpeta en los ajustes del juego.
location-readonly-flatpak = Los permisos de Flatpak comparten "{ $path }" en solo lectura, y el juego y el actualizador necesitan escribir en ella. Da al launcher permiso de escritura sobre ella o elige otra carpeta en los ajustes del juego.
location-outside-sandbox = "{ $path }" está fuera de lo que el sandbox de Flatpak comparte con Ichigo, así que ni el launcher ni el juego pueden verla. Elige la carpeta con el botón de carpeta de los ajustes del juego (así se comparte con el launcher) o da acceso al launcher.
location-other-app = "{ $path }" son los datos privados de otra aplicación Flatpak ({ $app }). Flatpak nunca los comparte, ni siquiera con acceso total a archivos. Mueve o copia el juego a otro sitio, o da acceso al launcher a esa carpeta concreta.
location-fix-command = Para dar acceso al launcher desde una terminal, ejecuta esto y vuelve a abrir el launcher:{ "\u000A" }{ $command }
location-portal-note = Esta carpeta se comparte a través del selector de archivos, así que solo funciona dentro de este sandbox. Para dar al launcher un acceso normal a ella, ejecuta esto y vuelve a abrir el launcher:{ "\u000A" }{ $command }
location-portal-note-plain = Esta carpeta se comparte a través del selector de archivos. Funciona, pero si ese permiso se retira tendrás que volver a elegir la carpeta.
location-headline-outside = Ichigo no puede acceder a la carpeta del juego
location-headline-readonly = La carpeta del juego es de solo lectura
location-headline-unusable = No se puede usar la carpeta del juego
location-banner-details = Detalles
location-dialog-title = No se puede usar la carpeta del juego
location-dialog-picked = No se puede usar esta carpeta
location-dialog-picked-detail = { $problem }{ "\u000A\u000A" }Aun así puedes conservarla, pero el juego no se iniciará hasta que se solucione.
location-choose-another = Elegir otra
location-keep = Conservar igualmente
location-copy-command = Copiar comando
location-command-copied = Comando copiado
location-status-portal = Compartida a través del selector de archivos

## startup errors
startup-error-heading = Ichigo no puede iniciarse
startup-error-body = No se pudo crear la carpeta de los runners (Wine, Proton), así que Ichigo no puede arrancar. Comprueba el espacio libre en disco y los permisos de tu carpeta de datos. Detalles: { $error }
