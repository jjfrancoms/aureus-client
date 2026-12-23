# Firma de Windows con SignPath Foundation

SignPath Foundation firma gratis los instaladores de Windows de proyectos de
código abierto. El editor que ve el usuario es "SignPath Foundation". El aviso
de SmartScreen no desaparece desde la primera versión: baja a medida que el
instalador firmado junta descargas.

Mientras la variable `SIGNPATH_ORGANIZATION_ID` del repositorio esté vacía, el
workflow de releases funciona igual que antes y Windows sale sin firma.

## 1. Antes de postular

- Activa la verificación en dos pasos (2FA) en tu cuenta de GitHub. La
  política de firma dice que todo el equipo la usa.
- Une el PR que agrega esta guía, porque SignPath revisa que la política de
  firma (CODE_SIGNING_POLICY.md) y la frase "Free code signing provided by
  SignPath.io, certificate by SignPath Foundation" estén publicadas.

## 2. Postular

En https://signpath.org/apply completa la solicitud. Datos del proyecto:

- Nombre: Aureus Launcher
- Repositorio: https://github.com/jjfrancoms/aureus-client
- Licencia: MIT
- Descargas: https://github.com/jjfrancoms/aureus-client/releases
- Política de firma: https://github.com/jjfrancoms/aureus-client/blob/main/CODE_SIGNING_POLICY.md
- Sistema de compilación: GitHub Actions en runners alojados por GitHub
- Qué se firma: el instalador NSIS (`*-setup.exe`) y el MSI de Windows

SignPath decide si acepta el proyecto y puede tardar unos días.

## 3. Cuando SignPath te apruebe

En SignPath (con 2FA activada):

1. En tu organización, agrega el sistema de compilación de confianza
   **GitHub.com** y enlázalo al proyecto.
2. Instala la **SignPath GitHub App** y dale acceso solo a `aureus-client`.
3. En el proyecto, crea una configuración de artefacto y pega el contenido de
   [`.signpath/artifact-configuration.xml`](../.signpath/artifact-configuration.xml).
4. Revisa que la política de firma (signing policy) pida aprobación manual.
5. Crea un token de API para un usuario con permiso de "submitter".

En GitHub, en **Settings → Secrets and variables → Actions** del repo:

| Tipo | Nombre | Valor |
| --- | --- | --- |
| Secret | `SIGNPATH_API_TOKEN` | El token de API de SignPath |
| Variable | `SIGNPATH_ORGANIZATION_ID` | El ID de tu organización en SignPath |
| Variable | `SIGNPATH_PROJECT_SLUG` | El slug del proyecto |
| Variable | `SIGNPATH_SIGNING_POLICY_SLUG` | El slug de la política de firma |
| Variable | `SIGNPATH_ARTIFACT_CONFIGURATION_SLUG` | El slug de la configuración de artefacto (vacío usa la de por defecto) |

Con `SIGNPATH_ORGANIZATION_ID` puesto, el próximo tag `v*` arma Windows en un
trabajo aparte: compila, manda los instaladores a SignPath, espera tu
aprobación (hasta 1 hora), comprueba la firma, vuelve a firmar los archivos
del actualizador, los sube a la release y actualiza `latest.json`. La release
se publica solo si todo eso termina bien.

## 4. Después de la primera versión firmada

- Cambia el texto de `CODE_SIGNING_POLICY.md`, del README y de las notas de la
  release para decir que Windows ya va firmado.
- Prueba que una instalación anterior se actualiza sola a la versión firmada.
