#!/usr/bin/env python3
# =============================================================================
# GENERADOR DE ICONOS DE LA CÁSCARA — ConstrucHub Suite PC (PC-F-C.1)
# =============================================================================
# QUÉ: renderiza el logo de la cáscara (placa azul profundo + casco de obra
#   ámbar, el mismo diseño de paginas/arranque/logo.svg) a los PNG y al ICO
#   que exige el empaquetado de Tauri 2:
#     icons/32x32.png · icons/128x128.png · icons/128x128@2x.png · icons/icon.ico
# POR QUÉ: los iconos del instalador NSIS/MSI (PC-F-F) y de la ventana nacen
#   del MISMO dibujo que la página de arranque — una sola identidad visual
#   para la marca; el supersampleo (dibujo a 1024 y reducción LANCZOS)
#   garantiza bordes suaves en los tamaños pequeños de Windows (16 px).
# CONVENCIÓN: herramienta de DISEÑO del repo, no de la CI — requiere Pillow
#   (pip install pillow) y se corre a mano cuando la marca cambie; los
#   artefactos (PNG/ICO) se commitean, así la CI nunca necesita Python.
# Uso: python3 scripts/generar-iconos.py <raíz del repo>
# =============================================================================
import sys
from pathlib import Path

from PIL import Image, ImageDraw

# Paleta de la marca (idéntica a logo.svg / arranque.css).
AZUL_PROFUNDO = (14, 42, 71, 255)      # placa de fondo
AMBAR = (246, 162, 27, 255)            # casco de obra
AMBAR_OSCURO = (217, 140, 15, 255)     # nervadura del casco
GRIS_AZULADO = (125, 146, 171, 255)    # línea de suelo

# El dibujo se hace a 1024 px (supersample x8 de la retícula de 128) y se
# reduce con LANCZOS: los arcos quedan limpios a 32 e incluso a 16 px.
LIENZO = 1024
ESCALA = LIENZO / 128


def esc(valor: float) -> int:
    """Lleva una coordenada de la retícula de 128 px al lienzo de 1024."""
    return round(valor * ESCALA)


def dibujar_logo() -> Image.Image:
    """Renderiza el logo (placa + casco de obra) en RGBA sobre transparente."""
    imagen = Image.new("RGBA", (LIENZO, LIENZO), (0, 0, 0, 0))
    plano = ImageDraw.Draw(imagen)

    # Placa redondeada de fondo (equivalente al <rect rx="28"> del SVG).
    plano.rounded_rectangle(
        [(0, 0), (LIENZO - 1, LIENZO - 1)], radius=esc(28), fill=AZUL_PROFUNDO
    )

    # Cúpula del casco: semicírculo superior de centro (64, 78) y radio 28
    # (pieslice 180→360 = mitad superior, cerrada plana por la cuerda).
    plano.pieslice(
        [(esc(36), esc(50)), (esc(92), esc(106))],
        start=180, end=360, fill=AMBAR,
    )

    # Nervadura central del casco (rectángulo redondeado ámbar oscuro).
    plano.rounded_rectangle(
        [(esc(58.5), esc(51)), (esc(69.5), esc(78))],
        radius=esc(2.4), fill=AMBAR_OSCURO,
    )

    # Ala del casco: barra horizontal con puntas redondeadas.
    plano.rounded_rectangle(
        [(esc(26), esc(78)), (esc(102), esc(88))],
        radius=esc(5), fill=AMBAR,
    )

    # Línea de suelo: detalle gris azulado que asienta la marca.
    plano.rounded_rectangle(
        [(esc(38), esc(98)), (esc(90), esc(104))],
        radius=esc(3), fill=GRIS_AZULADO,
    )

    return imagen


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("Uso: python3 scripts/generar-iconos.py <raíz del repo>")
    raiz = Path(sys.argv[1])
    carpeta_iconos = raiz / "src-tauri" / "icons"
    carpeta_iconos.mkdir(parents=True, exist_ok=True)

    maestro = dibujar_logo()

    # PNG de la lista de bundle.icon en tauri.conf.json.
    for lado, nombre in [(32, "32x32.png"), (128, "128x128.png"), (256, "128x128@2x.png")]:
        maestro.resize((lado, lado), Image.LANCZOS).save(
            carpeta_iconos / nombre, format="PNG", optimize=True
        )
        print(f"  · icons/{nombre} ({lado}x{lado})")

    # ICO multi-tamaño de Windows: una sola pieza con 16…256 para que el
    # explorador, la barra de tareas y el instalador escojan la suya.
    maestro.resize((256, 256), Image.LANCZOS).save(
        carpeta_iconos / "icon.ico",
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    print("  · icons/icon.ico (16/24/32/48/64/128/256)")


if __name__ == "__main__":
    main()
