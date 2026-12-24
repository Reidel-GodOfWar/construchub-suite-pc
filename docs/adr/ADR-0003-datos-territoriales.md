# ADR-0003 — Datos territoriales: una base local por territorio, sync opcional a su Neon

**Estado:** aprobada · **Fecha:** 2026-12-24 · **Fase:** PC-F-0
**Suplanta a:** — · **Relacionados:** [ADR-0002](ADR-0002-runtime-local-fiel.md)

## Contexto

El encargo es explícito: la app debe manejar **en el futuro** varias bases de
datos, una por territorio — «una base de datos para las obras de la Isla de la
Juventud y otra para las obras de Cayo Largo del Sur» — e **inicialmente solo
implementar la de la Isla de la Juventud**, con Neon como plataforma de
sincronización en la nube. Hoy la producción usa una sola base consolidada;
el escritorio debe nacer con el modelo territorial sin convertirlo en un
problema de código cuando llegue el segundo territorio.

## Decisión

**Perfil de territorio** como entidad de configuración local, no de código:

```
%APPDATA%/construchub-suite-pc/
├── runtime/                       # binarios y estado del runtime (ADR-0002)
├── datos/                         # UN CLÚSTER PostgreSQL embebido, UNA BASE por territorio
│   ├── territorio_isla_juventud   # ← activo hoy (creación: PC-F-D.1)
│   └── (territorio_cayo_largo)    # ← mañana: alta por UI, sin cambios de código
├── adjuntos/                      # blobs locales de ese territorio (PC-F-D.4)
└── perfiles.json                  # registro de perfiles + perfil activo + endpoint Neon de cada uno
```

Reglas del modelo:

1. **Aislamiento total por territorio**: las obras de la Isla de la Juventud y
   las de Cayo Largo jamás comparten base, esquema ni archivo. El servidor
   local (ADR-0002) arranca apuntando a la base del **perfil activo**;
   cambiar de territorio reinicia el runtime con la otra base (PC-F-C.3).
2. **Neon es el espejo del territorio, no su dueño**: cada perfil puede
   declarar el proyecto Neon que le corresponde (hoy
   `isla-juventud-db` — «Isla de la Juventud DB»; mañana `cayo-largo-db`).
   Ese endpoint se guarda **solo en la configuración local del usuario**
   (directriz 2 de AGENTS.md: jamás en el repo).
3. **El sync es opcional y siempre por territorio activo**: sin red la app es
   100% funcional; con red, el motor de sincronización (por diseñar en
   PC-F-E: LWW para lo transaccional, diff-pull para catálogos, diferencial
   para el módulo gestión) intercambia la base local con el Neon de ese
   territorio y de ningún otro.
4. **Alta de territorios futuros = dato, no código**: agregar «Cayo Largo del
   Sur» es crear el perfil desde el asistente (crea su base local, aplica
   migraciones, opcionalmente vincula su proyecto Neon). El registro de
   perfiles sabe listar, activar, renombrar y respaldar (PC-F-D.3).

## Alternativas consideradas

| Alternativa | Veredicto | Razón principal |
|---|---|---|
| Una sola base local con columna `territorio` | Descartada | Violación directa del encargo: mezcla obras de territorios distintos en un solo almacén; un borrado/respaldo/corrompimiento afecta a todos; el aislamiento es requisito, no preferencia |
| Un clúster PG completo por territorio | Descartada | Triplica puertos, memoria y mantenimiento para cero beneficio: una base por territorio dentro del mismo clúster da el mismo aislamiento lógico y físico (archivos separados) |
| Sync central: todas las bases locales hacia la Neon consolidada de producción | Descartada | Rompería el aislamiento territorial en la nube y acoplaría el escritorio a la base de la PWA en producción; cada territorio debe tener su espejo propio |

## Consecuencias

**Positivas**
- El requisito multi-territorio queda satisfecho **por construcción** el día
  que se necesite, sin tocar una línea de lógica.
- Respaldo/restauración por territorio como operación natural (PC-F-D.3).
- La PWA de producción y el escritorio pueden coexistir: no comparten base.

**Negativas / mitigaciones**
- Un mismo usuario con datos en dos territorios verá una base a la vez
  (conmutación con reinicio de runtime, segundos): se comunica claramente en
  el asistente (PC-F-C.3) — es el precio del aislamiento exigido.
- El diseño fino del motor de sincronización queda pendiente por fase
  (PC-F-E): este ADR fija el modelo de datos, no el algoritmo de réplica.
