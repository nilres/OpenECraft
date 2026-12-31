# Asistentes de cableado y montaje

El diseño del armario como lista de comprobación para el taller, en un ordenador o una tableta.

![El asistente de cableado con la lista de comprobación, el hilo actual con sus datos y el hilo resaltado en 3D](../../images/wiring-assistant.png)

## Asistente de cableado

**Asistente de cableado** (en la línea de EPLAN Smart Wiring): el espacio de trabajo
*Cableado* convierte los hilos tendidos del diseño del armario en una lista de
comprobación cómoda de usar con pantalla táctil para el taller – ordenada por
dispositivo, posición, sección o número de hilo – con el hilo actual resaltado en 3D, su
color, sección, longitud, longitud de pelado y la puntera o el terminal de cada extremo
(dos hilos que comparten una puntera doble, uno tras otro, *engastar junto con el cable
hacia …*), y el progreso en hilos y metros. Los hilos se marcan como cableados o como
problema (con una nota); las marcas se guardan en el proyecto, de modo que la
comprobación señala los hilos modificados en el esquema después de haberse cableado. La
versión web abre el asistente directamente con `…/#wiring` (escritorio: `--wiring`), lo
que convierte una tableta en el taller en un puesto de cableado económico; lista de
comprobación con estado como CSV.

Un hilo también se puede conectar **un extremo tras otro**: los botones con los dos puntos de
conexión marcan un extremo, el segundo deja el hilo cableado; hasta entonces cuenta la mitad
en el progreso. *Bloquear* retiene un hilo por ahora, con el motivo en la nota; un hilo
bloqueado se pasa por alto y solo *Restablecer* lo vuelve a abrir. El filtro *Modificado*
muestra los hilos modificados desde que se cablearon y los que ya no están en el proyecto. La
orden es `mark_wire` con el estado `from`, `to` o `locked`.

**Revisión:** la pestaña *Revisión* recorre los hilos cableados: *Correcto* o *Incorrecto* (con
lo que hay que corregir en la nota), filtrados por *Por comprobar*, *Comprobados* y *Requiere
corrección*. Con cada hilo queda registrado quién lo comprobó y cuándo. Un hilo incorrecto
vuelve a estar pendiente en *Cableado* y es un mensaje de la comprobación del proyecto; cableado
de nuevo, o modificado en el esquema, queda otra vez por comprobar. También pueden comprobar los
programas y agentes de IA, siempre con su propio nombre (`check_wire`), salvo que *Ajustes de
comprobación › Programas y agentes de IA* lo reserve a una persona.

## Asistente de montaje

**Asistente de montaje** (en la línea de EPLAN Smart Mounting): el conmutador *Montaje*
del espacio de trabajo *Cableado* enumera los elementos del diseño del armario en el
orden de montaje – recortes, carriles, canaletas y barras, dispositivos, accesorios y
después puerta y paredes – con el elemento actual resaltado en 3D, su posición, tamaño y
artículo, y el progreso. Los elementos se marcan como montados o como problema (con una
nota); la comprobación señala los elementos movidos o a los que se asignó otro artículo
después de haberse montado. Comandos `mounting_list`, `mark_mounted` y `remove_old_mounting_marks`; lista de
comprobación con estado como CSV.

Un hilo o elemento pulsado en la vista 2D o 3D se hace visible en su lista de
comprobación; Ajustes › Apariencia › *Desplazarse hasta el hilo o componente seleccionado*
lo desactiva.

## La vista 3D de los asistentes

La vista se gira hacia cada hilo o elemento que pasa a ser el actual; *Mantener la vista* conserva en su
lugar el ángulo, el zoom y el sitio, y *Ajustar* encuadra de nuevo el actual. El equipamiento es opaco,
translúcido u oculto: el elemento actual, o los dispositivos en ambos extremos del hilo actual,
permanecen siempre opacos. El hilo actual se dibuja en el color de la selección en todo su recorrido, sea
cual sea su propio color.

## Encontrar por un código escaneado

Ambos asistentes tienen un campo para un **código escaneado o escrito**. Un lector de códigos de barras o
QR que funciona como un teclado escribe el código y envía Intro, y el campo queda listo para el
siguiente. En el asistente de cableado, un código es el identificador de un hilo en las listas para
máquinas de hilos, un número de hilo, un punto de conexión (`-K1:A1`) o un dispositivo (`-K1`); en el
asistente de montaje, una designación de dispositivo o un número de artículo. Una designación se
encuentra también sin su estructura. De varios resultados viene primero el primero que aún requiere
trabajo, e Intro o el mismo código otra vez pasa al siguiente. El comando es `find_by_code`.
