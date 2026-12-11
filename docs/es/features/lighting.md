# Cálculo de iluminación

Calcular la luz de las luminarias en las salas de un plano: la iluminancia en el plano de trabajo como mapa, el campo de luminarias que necesita una sala y un informe de lo que cada sala pide y alcanza.

## Qué se calcula

El cálculo toma las salas tal como las tiene la [disposición](panel-layout.md): sus
plantas, alturas y paredes interiores, y las luminarias colocadas en ellas. Nada se
dibuja por segunda vez.

- **Luminarias**: los elementos de una sala cuyo artículo es una luminaria de la
  instalación del edificio. La del techo puede colgar bajo él y girarse; su luz es la
  distribución luminosa de su artículo
  ([distribuciones luminosas](#distribuciones-luminosas)).
- **Plano de trabajo**: la iluminancia se calcula en los puntos de una malla sobre el
  plano de trabajo de la sala, sin una franja a lo largo de las paredes. La distancia
  de los puntos sigue el tamaño de la sala (0,2 m en una sala de 1 m, 1 m en una de
  10 m).
- **Luz directa**: la luz de cada luminaria llega a cada punto según la ley de la
  inversa del cuadrado, con la intensidad que su distribución luminosa tiene en esa
  dirección; las paredes le hacen sombra.
- **Luz reflejada**: techo, paredes y suelo se dividen en parches que reenvían la luz
  que reciben, según su reflectancia, hasta que no queda nada por reenviar. Una pared
  interior mantiene la luz en su lado.
- **Mobiliario**: escritorios, estanterías, paredes de separación y máquinas son
  prismas que dan sombra y reflejan la luz; los armarios que están en una sala son
  prismas así sin dibujarse de nuevo. Un punto del plano de trabajo dentro de un prisma
  que lo atraviesa no forma parte del plano
  ([mobiliario y áreas de tarea](#mobiliario-y-áreas-de-tarea)).
- **Áreas de tarea**: rectángulos a una altura donde la luz se calcula en puntos
  propios y debe alcanzar lo que se hace allí.
- **Resultado**: la iluminancia mantenida en promedio, en el punto más oscuro y en el
  más claro, la uniformidad (punto más oscuro entre el promedio), la iluminancia de las
  paredes y del techo, el flujo luminoso, la potencia y la potencia por superficie.

El resultado es una ayuda de planificación, no una verificación según una norma: la
iluminancia mantenida de la sala con su mobiliario, sin luz natural.

## Distribuciones luminosas

Un artículo toma la distribución luminosa que publica su fabricante, como archivo
EULUMDAT (`.ldt`) o IES (`.ies`), en la pestaña *Gráficos* del
[editor de artículos](parts.md), que la muestra como diagrama polar con su flujo
luminoso. Se guarda con el artículo, en el proyecto y en el servidor de artículos. Las
luminarias genéricas del catálogo tienen una.

| El artículo tiene | El cálculo usa |
| --- | --- |
| Una distribución luminosa | Las intensidades del archivo, giradas con la luminaria |
| Solo un flujo luminoso (`Luminous flux: 3600 lm` en sus datos técnicos) | Una superficie mate que ilumina hacia abajo con ese flujo; los resultados la nombran como estimada |
| Ninguno de los dos | Nada: la luminaria queda a oscuras, y la comprobación la nombra |

## Las entradas de una sala

| Entrada | Significado | Valor predeterminado |
| --- | --- | --- |
| *Uso* | Para qué sirve la sala: oficina, sala de reuniones, pasillo, taller, salón y otros, cada uno con la iluminancia y la uniformidad que pide (`list_lighting_uses`) | Ninguno |
| *Iluminancia requerida*, *Uniformidad requerida* | Los valores introducidos van antes que los del uso | Los del uso |
| *Plano de trabajo* | Altura sobre el suelo | 750 mm |
| *Zona perimetral* | Franja a lo largo de las paredes que no forma parte del plano de trabajo | 500 mm |
| Reflectancias | Del techo, de las paredes y del suelo | 0,7, 0,5, 0,2 |
| *Factor de mantenimiento* | La parte de la luz que queda con lámparas envejecidas y superficies sucias | 0,8 |

Los valores de los usos son los publicados habitualmente a partir de EN 12464-1 para
los lugares de trabajo (una oficina 500 lx con una uniformidad de 0,6, un pasillo
100 lx con 0,4) y valores orientativos habituales para las viviendas.

## Mobiliario y áreas de tarea

*Iluminación › Mobiliario* coloca un mueble en la sala elegida; *Datos de iluminación*
ofrece lo mismo en *Mobiliario y áreas de tarea*.

| Tipo | Ancho × profundidad × altura | Reflectancia |
| --- | --- | --- |
| *Escritorio* (`desk`) | 1600 × 800 × 750 mm | 0,5 |
| *Estantería* (`shelf`) | 1000 × 400 × 2000 mm | 0,5 |
| *Pared de separación* (`partition`) | 1600 × 60 × 1600 mm | 0,5 |
| *Máquina* (`machine`) | 2000 × 1000 × 1800 mm | 0,3 |

Un mueble es un prisma. Su nombre, posición, giro, tamaño, altura sobre el suelo (una
estantería en una pared) y reflectancia se ajustan en *Datos de iluminación*, y se
arrastra a su sitio en la vista de iluminación. Da sombra a la luz de las luminarias y
a la que reflejan las superficies, y sus caras reflejan luz ellas mismas.

*Iluminación › Área de tarea* añade un área de tarea: un rectángulo donde la luz se
calcula en puntos propios. Con un mueble elegido queda sobre su parte superior y se
mueve, gira y sube con él. Un área de tarea debe alcanzar la iluminancia y la
uniformidad de su uso, o valores introducidos, o los de su sala. La franja de 500 mm
alrededor debe alcanzar el escalón inferior, con una uniformidad de 0,4.

| Área de tarea | Franja alrededor |
| --- | --- |
| 750 lx y más | 500 lx |
| 500 lx | 300 lx |
| 300 lx | 200 lx |
| 200 lx | 150 lx |
| Menos | El mismo valor |

Un clic en lo elegido elige lo que hay debajo: el escritorio bajo su área de tarea.
*Eliminar* quita de su sala el mueble o el área de tarea elegidos.

## El espacio de trabajo Iluminación

*Herramientas › Iluminación* abre el espacio de trabajo *Iluminación* con su pestaña
([interfaz de usuario](../user-interface.md)).

- La *Vista de iluminación* muestra las salas de un nivel con sus luminarias y la
  iluminancia como bandas de color, isolíneas y valores; *3D* muestra las salas con la
  iluminancia de sus techos, paredes y suelos. Una luminaria del techo se arrastra a
  su nueva posición y el mapa la sigue.
- *Datos de iluminación* contiene las entradas de la sala elegida, o la posición, la
  suspensión y el giro de la luminaria elegida.
- *Resultados de iluminación* lista las salas con lo requerido y lo alcanzado.
- El mobiliario y las áreas de tarea se dibujan en el plano y en 3D, y se eligen y
  arrastran como las luminarias; un área de tarea muestra su iluminancia media, y
  *Resultados de iluminación* lista las áreas de tarea bajo sus salas.

Las salas se calculan en segundo plano cada vez que cambian.

## Un campo de luminarias

Con una sala elegida, *Datos de iluminación* ofrece las luminarias de techo bajo *Campo
de luminarias*. *Distribuir* coloca en el techo el campo regular más pequeño de la
luminaria elegida que alcanza la iluminancia requerida, en un solo paso de deshacer. El
número se halla calculando campos de filas y columnas, no a partir de una tabla. Las
luminarias que hay allí dejan sitio al campo, o se quedan y cuentan con *Conservar las
luminarias del techo*.

## Informe y exportación

| Salida | Dónde | Contenido |
| --- | --- | --- |
| Informe *Iluminación de las salas (iluminancia)* (`lighting`) | Panel *Informes*, una página de informe, `report` | Una fila por sala: uso, valores requeridos, iluminancia media y mínima, uniformidad, luminarias, flujo luminoso, potencia, potencia por superficie y si la sala alcanza lo que pide |
| Exportación *Informe de iluminación* como PDF (`lighting_report_pdf`) | *Archivo › Exportación*, `export` | Una página por sala: la planta con el mapa, sus valores y su leyenda, los resultados, las bases del cálculo, las luminarias con sus artículos y la nota de que es una ayuda de planificación |
| Exportación *Informe de iluminación* como SVG (`lighting_report`) | *Archivo › Exportación*, `export` | Las mismas hojas una debajo de otra en un solo dibujo |
| Exportación *Salas y luminarias para DIALux y Relux* como STF (`lighting_stf`) | *Archivo › Exportación*, `export` | Las salas con su contorno, altura, plano de trabajo, puertas y ventanas y las luminarias en su sitio, giradas como aquí; una sección por clase de luminaria con fabricante, número de pedido, tamaño, potencia y flujo luminoso |
| Exportación *Salas y luminarias para DIALux y Relux* como IFC (`lighting_ifc`) | *Archivo › Exportación*, `export` | IFC 2x3: los edificios con una planta por nivel, un espacio por sala con la iluminancia que pide, y las luminarias en sus salas con su tipo (fabricante, número de pedido, potencia, flujo luminoso) |

Ambas exportaciones del informe toman las salas que tienen luminarias o piden luz; la
opción `room` da la hoja de una sola sala.

Los dos archivos para DIALux y Relux llevan todas las salas y sus luminarias a otro
programa de iluminación, para que allí no se dibuje ninguna de las dos por segunda
vez; `lighting_stf` admite también la opción `room`. No nombran ninguna distribución
luminosa: el otro programa encuentra la luminaria por fabricante y número de pedido,
o su archivo LDT o IES se asigna allí. STF no tiene descripción pública; el archivo
contiene lo que escriben exportadores abiertos de este formato. El archivo IFC se
releyó con el lector IFC de FreeCAD. Ninguno de los dos archivos se ha abierto aún
en DIALux evo ni en ReluxDesktop.

El informe lista las áreas de tarea de una sala debajo de ella. La hoja de una sala las
presenta con lo que piden, lo que reciben, la media de la franja alrededor y si lo
alcanzan.

## Comprobación

La comprobación *Iluminación: salas y luminarias* de la comprobación del proyecto
nombra, en cuanto una sala está preparada para el cálculo: un uso que no está en la
tabla, un plano de trabajo que no queda bajo el techo, luminarias fuera de la planta de
su sala, luminarias calculadas solo a partir de su flujo luminoso y luminarias que
quedan a oscuras.

La comprobación nombra también el mobiliario y las áreas de tarea cuyo centro está
fuera de la planta de su sala.

## Línea de comandos

Todo lo que hace el espacio de trabajo es un comando de la
[línea de comandos](../command-line.md) y del servidor MCP:

```bash
openecraft-cli new_project --example office_lighting --path office.oec
openecraft-cli list_lighting_uses -p office.oec
openecraft-cli set_room_lighting -p office.oec --room +MR1 --use meeting --plane 750
openecraft-cli import_photometry -p office.oec --path panel.ldt --part PRJ.PANEL-LED-600
openecraft-cli estimate_luminaires -p office.oec --room +MR1 --part PRJ.PANEL-LED-600
openecraft-cli arrange_luminaires -p office.oec --room +MR1 --part PRJ.PANEL-LED-600
openecraft-cli add_furniture -p office.oec --room +MR1 --kind shelf --x 4700 --z 2000 --angle 90
openecraft-cli add_task_area -p office.oec --room +MR1 --x 1000 --z 1000 --use office
openecraft-cli calculate_lighting -p office.oec --room +MR1
openecraft-cli report -p office.oec --kind lighting --format csv
openecraft-cli export -p office.oec --format lighting_report_pdf --path lighting.pdf
openecraft-cli export -p office.oec --format lighting_report --options room=+MR1 --path meeting.svg
openecraft-cli export -p office.oec --format lighting_stf --path office.stf
openecraft-cli export -p office.oec --format lighting_ifc --path office.ifc
```

`list_lighting` lista las salas con sus entradas y luminarias, `set_luminaire` mueve,
cuelga o gira una luminaria, y `calculate_lighting` con `--points` da también el valor
en cada punto de la malla.

`add_furniture`, `set_furniture` y `delete_furniture` colocan mobiliario en una sala,
lo cambian y lo quitan, `add_task_area`, `set_task_area` y `delete_task_area` hacen lo
mismo con las áreas de tarea, y `calculate_lighting` da los valores de cada área de
tarea.

## El ejemplo

El proyecto de ejemplo *19 · Iluminación de oficinas* (`office_lighting`) tiene una
oficina diáfana, un pasillo y una sala de reuniones en un nivel: paneles LED con su
propia distribución luminosa en las oficinas, downlights en el pasillo, cada sala con
el campo que *Distribuir* le da, el plano de instalación del nivel y el informe de las
salas como páginas.

La oficina está amueblada con dos bloques de escritorios y una estantería, la sala de
reuniones con su mesa; cada escritorio y la mesa son un área de tarea que alcanza lo
que pide su sala.
