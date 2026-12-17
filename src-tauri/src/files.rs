//! Acciones 4, 5, 5b y 6 del catálogo: buscar archivos, crear carpetas, crear
//! archivos (vacíos) y mover archivos y carpetas.
//!
//! Las dos últimas escriben en el disco, así que siguen el patrón de dos
//! fases: [`prepare_file_operation`] solo valida y deja la operación «armada»
//! con una caducidad de dos minutos; nada se escribe hasta que el usuario
//! aprueba en el diálogo de confirmación, que llama a
//! [`confirm_file_operation`]. Además, al confirmar se **revalida** todo, por si
//! el disco cambió entre la preparación y la aprobación.
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use flate2::read::DeflateDecoder;
use image::imageops::FilterType;
use serde::Serialize;
use tauri::State;

use crate::model::{
    human_size, now_iso, AuditInput, FileHit, FileOpOutcome, FileOpRequest, FindFilesRequest,
    PendingOperation,
};
use crate::paths;
use crate::policy::{self, all_roots, ensure_permitted, roots_for_scope};
use crate::state::{now_ms, AppState, Inner};

/** Tope duro de resultados, aunque el frontend pida más. */
const MAX_RESULTS: u32 = 500;

/**
 * Cuántas entradas (archivos y carpetas) se inspeccionan como máximo en una
 * búsqueda. El recorrido es por niveles, así que un árbol enorme no impide
 * encontrar un archivo que está en un primer nivel.
 */
const MAX_ENTRIES: usize = 50_000;

/**
 * Carpetas de trabajo que no aportan resultados útiles al usuario y que sí
 * pueden contener decenas de miles de archivos (dependencias, compilaciones,
 * cachés). Se podan solo al descender, nunca si la raíz pedida es una de ellas.
 */
const SKIP_DIR_NAMES: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    "dist",
    "build",
    ".next",
    ".nuxt",
    ".venv",
    "venv",
    "__pycache__",
    ".cache",
    ".gradle",
];

/** Antigüedad de una operación armada: dos minutos. */
const PENDING_TTL_MS: i64 = 120_000;

/* ------------------------------------------------------------------ */
/* Búsqueda                                                            */
/* ------------------------------------------------------------------ */

/** Normaliza mayúsculas, minúsculas y tildes comunes en español y latín. */
fn normalize_str(s: &str) -> String {
    s.chars()
        .map(|c| match c.to_ascii_lowercase() {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            other => other,
        })
        .collect()
}

/** Stop-words de español e inglés que se ignoran al filtrar tokens. */
const STOP_WORDS: &[&str] = &[
    "de", "del", "la", "el", "los", "las", "en", "un", "una", "unos", "unas",
    "y", "o", "como", "para", "por", "con", "al", "a", "que", "su", "sus",
    "se", "es", "son", "fue", "ser", "lo", "le", "les", "nos", "te", "me",
    "mi", "tu", "si", "no", "ni", "ya", "the", "of", "and", "in", "to", "a",
    "an", "is", "at", "or", "but", "not",
];

/**
 * Coincide el nombre de un elemento con la consulta del usuario.
 * Soporta:
 * 1. Búsqueda por extensión («.pdf»)
 * 2. Coincidencia por subcadena exacta (insensible a mayúsculas y acentos)
 * 3. Coincidencia compacta alfanumérica (PascalCase, kebab-case, snake_case)
 * 4. Coincidencia flexible por palabras clave y raíces (tolerando plurales y stop-words)
 *    - Cada token significativo se busca como subcadena en el nombre compacto (prefijo parcial).
 *    - Para consultas largas (≥3 tokens significativos) se acepta ≥60% de coincidencia.
 *    - Para consultas cortas (1-2 tokens) se exige el 100%.
 */
fn matches(name: &str, query: &str) -> bool {
    let q_trimmed = query.trim();
    if q_trimmed.is_empty() {
        return false;
    }

    // 1. «.pdf» busca por extensión
    if let Some(ext) = q_trimmed.strip_prefix('.') {
        if !ext.is_empty() {
            let name_lower = name.to_lowercase();
            return name_lower.ends_with(&format!(".{}", ext.to_lowercase()));
        }
    }

    let norm_name = normalize_str(name);
    let norm_query = normalize_str(q_trimmed);

    // 2. Subcadena directa con acentos y mayúsculas normalizados
    if norm_name.contains(&norm_query) {
        return true;
    }

    // 3. Subcadena compacta alfanumérica
    // Ej: «LosEstudiosDeCasos» coincide con «estudios de casos»
    let compact_name: String = norm_name.chars().filter(|c| c.is_alphanumeric()).collect();
    let compact_query: String = norm_query.chars().filter(|c| c.is_alphanumeric()).collect();

    if !compact_query.is_empty() && compact_name.contains(&compact_query) {
        return true;
    }

    // 4. Búsqueda por palabras clave significativas (subcadena parcial y raíces)
    let (matched, total) = count_matched_tokens(&compact_name, &norm_query);
    match total {
        0 => false,
        1 | 2 => matched == total, // palabras cortas: exigir el 100%
        3 | 4 => matched >= total - 1, // 3-4 tokens: tolera 1 fallo
        _ => {
            // 5+ tokens (consulta larga): umbral del 60%
            matched * 10 >= total * 6
        }
    }
}

/**
 * Cuenta cuántas palabras clave de la consulta aparecen en el nombre compacto.
 * Devuelve `(coincidencias, total)`; se usa también para el segundo pase laxo
 * (consultas de varias palabras donde solo coincide una parte).
 */
fn count_matched_tokens(compact_name: &str, norm_query: &str) -> (usize, usize) {
    let tokens: Vec<&str> = norm_query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    if tokens.is_empty() {
        return (0, 0);
    }

    // Filtra stop-words; si todos son stop-words, los incluye todos
    let significant: Vec<&str> = tokens
        .iter()
        .copied()
        .filter(|t| !STOP_WORDS.contains(t) && t.len() >= 2)
        .collect();

    let tokens_to_check: &[&str] = if significant.is_empty() {
        &tokens
    } else {
        &significant
    };

    // Para cada token se acepta:
    //   a) El token literal como subcadena del nombre compacto
    //   b) La raíz (sin plural) como subcadena
    //   c) El token como prefijo de alguna «palabra» del nombre compacto
    //      (tolerancia de 3 primeros caracteres para cubrir variantes de raíces)
    let mut matched = 0usize;
    for &token in tokens_to_check {
        let stem = stem_word(token);
        if compact_name.contains(token) || compact_name.contains(stem) {
            matched += 1;
            continue;
        }
        // Coincidencia parcial de prefijo: ≥4 caracteres del token en el nombre
        if token.len() >= 4 {
            let prefix = &token[..token.len().min(token.len() - 1)];
            if compact_name.contains(prefix) {
                matched += 1;
                continue;
            }
        }
        // Coincidencia parcial de prefijo de la raíz: ≥4 caracteres
        if stem.len() >= 4 {
            let stem_prefix = &stem[..stem.len().min(stem.len() - 1)];
            if compact_name.contains(stem_prefix) {
                matched += 1;
            }
        }
    }

    (matched, tokens_to_check.len())
}

/**
 * Coincidencia laxa para consultas de varias palabras: acepta nombres donde
 * aparece al menos una palabra clave (p. ej. «informe tesis» encuentra
 * «tesis_final.docx»). Solo se usa como relleno si la búsqueda estricta no
 * llena el límite pedido.
 */
fn loose_match_count(name: &str, query: &str) -> Option<usize> {
    let q = query.trim();
    if q.is_empty() || q.starts_with('.') {
        return None;
    }
    let norm_name = normalize_str(name);
    let compact_name: String = norm_name.chars().filter(|c| c.is_alphanumeric()).collect();
    let norm_query = normalize_str(q);
    let (matched, total) = count_matched_tokens(&compact_name, &norm_query);
    if total >= 2 && matched >= 1 && matched < total {
        Some(matched)
    } else {
        None
    }
}

/** Obtiene una raíz básica para tolerar singular y plural en español. */
fn stem_word(w: &str) -> &str {
    if w.len() > 4 {
        if let Some(s) = w.strip_suffix("es") {
            return s;
        }
        if let Some(s) = w.strip_suffix('s') {
            return s;
        }
    }
    w
}

/// Traduce una entrada del disco a un resultado presentable.
fn to_hit(path: &Path, scope: &str) -> Option<FileHit> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.is_symlink() {
        // Los enlaces simbólicos se saltan: apuntan fuera de la raíz autorizada
        // o crearían ciclos en el recorrido.
        return None;
    }
    let is_directory = meta.is_dir();
    let name = path.file_name()?.to_string_lossy().to_string();
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| chrono::DateTime::from_timestamp(d.as_secs() as i64, 0))
        .flatten()
        .map(|t| t.to_rfc3339())
        .unwrap_or_default();

    Some(FileHit {
        // La ruta de presentación va sin el prefijo verbatim que `canonicalize`
        // añade en Windows, para que coincida con lo que ve el usuario.
        path: crate::paths::strip_verbatim(path).to_string_lossy().to_string(),
        name,
        is_directory,
        size_bytes: if is_directory { 0 } else { meta.len() },
        size_label: if is_directory {
            "carpeta".to_string()
        } else {
            human_size(meta.len())
        },
        modified_at: modified,
        scope: scope.to_string(),
    })
}

/// Busca archivos y carpetas dentro de las carpetas autorizadas.
///
/// Nunca sale de las raíces: cada candidato se comprueba contra las raíces
/// canónicas y los enlaces simbólicos se saltan.
#[tauri::command]
pub fn find_files(
    state: State<'_, AppState>,
    request: FindFilesRequest,
) -> Result<Vec<FileHit>, String> {
    paths::ensure_plain_text(&request.query, "búsqueda")?;
    let profile = state.profile()?;
    ensure_permitted(&profile, "find_files")?;

    let limit = request.limit.unwrap_or(100).clamp(1, MAX_RESULTS);
    let scope = request.scope.as_deref().unwrap_or("all");

    // Se pueden pasar las búsquedas explícitamente por una de las raíces.
    let roots = match request
        .root
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        Some(raw) => {
            let allowed = paths::canonical_roots(&all_roots(&profile));
            vec![paths::resolve_in_roots(raw, &allowed, false)?]
        }
        None => roots_for_scope(&profile, Some(scope)),
    };
    if roots.is_empty() {
        return Err("No hay ninguna carpeta autorizada donde buscar.".to_string());
    }

    search_files(&roots, &request.query, limit, request.folders_only)
}

/// Recorre las raíces por niveles y devuelve las coincidencias.
///
/// El recorrido es BFS (primero todo un nivel y después sus subcarpetas) en vez
/// de DFS. Con DFS, una carpeta enorme como `Proyectos` podía agotar el tope de
/// entradas antes de volver al nivel superior, y un archivo suelto en la raíz
/// («pago.pdf» en Documentos) nunca llegaba a verse. Con BFS, los archivos
/// superficiales se encuentran siempre antes de bajar.
///
/// Es `pub` para que los benchmarks de `benches/files_search.rs` puedan medirla
/// sin depender del estado de Tauri. No es parte de la API pública de la app.
pub fn search_files(
    roots: &[PathBuf],
    query: &str,
    limit: u32,
    folders_only: bool,
) -> Result<Vec<FileHit>, String> {
    // Las raíces deben tener la misma forma canónica con la que luego se
    // comprueba la contención: en Windows `canonicalize` añade el prefijo
    // verbatim `\\?\`, y una entrada `C:\…` quedaría fuera de su raíz
    // `\\?\C:\…` (la búsqueda devolvería siempre cero resultados).
    let mut queue: VecDeque<(PathBuf, &'static str)> = roots
        .iter()
        .filter_map(|root| {
            std::fs::canonicalize(root)
                .ok()
                .map(|dir| (dir, scope_label_of(root)))
        })
        .collect();
    if queue.is_empty() {
        return Err("No hay ninguna carpeta autorizada donde buscar.".to_string());
    }
    let canonical_roots: Vec<PathBuf> = queue.iter().map(|(dir, _)| dir.clone()).collect();

    let mut hits: Vec<FileHit> = Vec::new();
    let mut loose_hits: Vec<(usize, FileHit)> = Vec::new();
    let mut visited = 0usize;
    let max_collect = MAX_RESULTS as usize;

    // No se corta el recorrido al alcanzar `limit`: se siguen inspeccionando
    // entradas (hasta MAX_ENTRIES) para poder ordenar por relevancia y así un
    // archivo exacto más profundo no queda fuera porque antes aparecieron
    // muchos resultados parciales superficiales.
    'search: while let Some((dir, dir_scope)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            // Sin permisos o la carpeta desapareció entre pasadas.
            continue;
        };
        for entry in entries.flatten() {
            if visited >= MAX_ENTRIES || hits.len() >= max_collect {
                break 'search;
            }
            visited += 1;
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if !canonical_roots.iter().any(|root| path.starts_with(root)) {
                continue;
            }
            // `Program Files` y similares nunca están en las raíces, pero un
            // punto de montaje dentro de una carpeta personal sí podría apuntar
            // al disco del sistema.
            if paths::is_forbidden_system_path(&path) {
                continue;
            }
            if file_type.is_dir() && !should_skip_dir(&path) {
                queue.push_back((path.clone(), dir_scope));
            }
            if folders_only && !file_type.is_dir() {
                continue;
            }
            if let Some(hit) = to_hit(&path, dir_scope) {
                if matches(&hit.name, query) {
                    hits.push(hit);
                } else if loose_hits.len() < max_collect {
                    if let Some(matched) = loose_match_count(&hit.name, query) {
                        loose_hits.push((matched, hit));
                    }
                }
            }
        }
    }

    // El nombre exacto pedido primero, luego los que empiezan por la consulta,
    // luego carpetas; a igualdad, lo más reciente arriba.
    hits.sort_by(|a, b| {
        name_rank(&b.name, query)
            .cmp(&name_rank(&a.name, query))
            .then_with(|| b.is_directory.cmp(&a.is_directory))
            .then_with(|| b.modified_at.cmp(&a.modified_at))
    });

    let wanted = limit as usize;
    // Si la búsqueda estricta no llenó el límite, se completa con coincidencias
    // parciales de consultas de varias palabras (más palabras coincidentes
    // primero). Así «informe tesis» también encuentra «tesis_final.docx».
    if hits.len() < wanted && !loose_hits.is_empty() {
        loose_hits.sort_by(|(ma, a), (mb, b)| {
            mb.cmp(ma)
                .then_with(|| name_rank(&b.name, query).cmp(&name_rank(&a.name, query)))
                .then_with(|| b.is_directory.cmp(&a.is_directory))
                .then_with(|| b.modified_at.cmp(&a.modified_at))
        });
        let remaining = wanted - hits.len();
        hits.extend(
            loose_hits
                .into_iter()
                .take(remaining)
                .map(|(_, hit)| hit),
        );
    }
    hits.truncate(wanted);
    Ok(hits)
}

/// Prioridad del nombre frente a la consulta: 2 exacto, 1 empieza por ella, 0 resto.
fn name_rank(name: &str, query: &str) -> u8 {
    if is_exact_name(name, query) {
        2
    } else {
        let norm_name = normalize_str(name);
        let norm_query = normalize_str(query.trim());
        if !norm_query.is_empty() && norm_name.starts_with(&norm_query) {
            1
        } else {
            0
        }
    }
}

/// ¿El nombre coincide exactamente con la consulta, con extensión o sin ella?
fn is_exact_name(name: &str, query: &str) -> bool {
    let name = normalize_str(name);
    let query = normalize_str(query.trim());
    if query.is_empty() {
        return false;
    }
    name == query || file_stem(&name) == file_stem(&query)
}

/// Nombre sin la extensión final (si la tiene).
fn file_stem(value: &str) -> &str {
    value.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(value)
}

/// ¿Es una carpeta de trabajo/caché que conviene podar al descender?
fn should_skip_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| SKIP_DIR_NAMES.iter().any(|skip| skip.eq_ignore_ascii_case(name)))
}

/// Etiqueta de ámbito de una raíz concreta.
fn scope_label_of(root: &Path) -> &'static str {
    for (label, path) in policy::default_roots() {
        if path == root {
            return match label {
                "Escritorio" => "desktop",
                "Documentos" => "documents",
                "Descargas" => "downloads",
                "Imágenes" => "pictures",
                _ => "music",
            };
        }
    }
    "extra"
}

/* ------------------------------------------------------------------ */
/* Operaciones de escritura                                            */
/* ------------------------------------------------------------------ */

/** Title y resumen que ve el usuario en el diálogo de confirmación. */
fn describe(request: &FileOpRequest, resolved: &ResolvedOp) -> (String, String, Vec<String>) {
    match request {
        FileOpRequest::CreateFolder { .. } => (
            "Crear carpeta".to_string(),
            format!("Se creará la carpeta «{}».", resolved.primary()),
            vec![resolved.primary()],
        ),
        FileOpRequest::CreateFile { .. } => (
            "Crear archivo".to_string(),
            format!("Se creará el archivo vacío «{}».", resolved.primary()),
            vec![resolved.primary()],
        ),
        FileOpRequest::Move { sources, .. } => (
            "Mover archivos y carpetas".to_string(),
            format!(
                "Se moverán {} elemento(s) a «{}».",
                sources.len(),
                resolved.primary()
            ),
            resolved.details(),
        ),
    }
}

/// Rutas ya validadas de una operación, listas para ejecutar.
struct ResolvedOp {
    target: PathBuf,
    sources: Vec<PathBuf>,
    parent: PathBuf,
}

impl ResolvedOp {
    fn primary(&self) -> String {
        self.target.to_string_lossy().to_string()
    }
    fn details(&self) -> Vec<String> {
        let mut details: Vec<String> = self
            .sources
            .iter()
            .map(|p| format!("{} → {}", p.display(), self.target.display()))
            .collect();
        details.push(format!("Destino: {}", self.target.display()));
        details
    }
}

/** Valida la petición y devuelve las rutas reales, sin tocar el disco. */
fn resolve_request(request: &FileOpRequest, roots: &[PathBuf]) -> Result<ResolvedOp, String> {
    match request {
        FileOpRequest::CreateFolder { path } => {
            let target = paths::resolve_in_roots(path, roots, true)?;
            if target.exists() {
                return Err(format!(
                    "«{}» ya existe. Elige otro nombre de carpeta.",
                    target.display()
                ));
            }
            let parent = target
                .parent()
                .ok_or("La carpeta destino no tiene un directorio padre válido.")?
                .to_path_buf();
            Ok(ResolvedOp {
                target,
                sources: Vec::new(),
                parent,
            })
        }
        FileOpRequest::CreateFile { path } => {
            let target = paths::resolve_in_roots(path, roots, true)?;
            if target.exists() {
                return Err(format!(
                    "«{}» ya existe. Elige otro nombre de archivo.",
                    target.display()
                ));
            }
            // El archivo se crea vacío: debe traer nombre con extensión.
            match target.file_name().and_then(|n| n.to_str()) {
                Some(name) if name.contains('.') && !name.starts_with('.') => {}
                _ => {
                    return Err(
                        "Indica el nombre del archivo con su extensión (p. ej. notas.txt)."
                            .to_string(),
                    )
                }
            }
            // No se crean scripts ni ejecutables que luego podrían lanzarse.
            if let Some(name) = target.file_name() {
                if paths::is_shell_reference(&name.to_string_lossy()) {
                    return Err(
                        "Por seguridad no se crean scripts ni ejecutables.".to_string(),
                    );
                }
            }
            // La carpeta padre debe existir: no se crean árboles de carpetas.
            let parent = target
                .parent()
                .ok_or("La ruta destino no tiene una carpeta padre válida.")?
                .to_path_buf();
            if !parent.is_dir() {
                return Err(format!(
                    "La carpeta «{}» no existe. Crea primero la carpeta.",
                    parent.display()
                ));
            }
            Ok(ResolvedOp {
                target,
                sources: Vec::new(),
                parent,
            })
        }
        FileOpRequest::Move {
            sources,
            destination,
        } => {
            if sources.is_empty() {
                return Err("No se indicó ningún archivo que mover.".to_string());
            }
            if sources.len() > 100 {
                return Err("No se pueden mover más de 100 elementos a la vez.".to_string());
            }
            let target = paths::resolve_in_roots(destination, roots, false)?;
            if !target.is_dir() {
                return Err(format!(
                    "El destino «{}» no es una carpeta existente.",
                    target.display()
                ));
            }
            let parent = target.clone();

            let mut resolved_sources = Vec::new();
            for raw in sources {
                // Archivos y carpetas: `resolve_in_roots` ya exige que existan
                // y que estén dentro de las raíces autorizadas.
                let source = paths::resolve_in_roots(raw, roots, false)?;
                if source == target {
                    return Err("El origen y el destino son el mismo.".to_string());
                }
                if target.starts_with(&source) {
                    return Err("No se puede mover un archivo dentro de sí mismo.".to_string());
                }
                // Un archivo con el mismo nombre ya en destino se pisaría sin
                // preguntar: se rechaza para no perder datos.
                if let Some(name) = source.file_name() {
                    if target.join(name).exists() {
                        return Err(format!(
                            "«{}» ya existe en el destino. No se sobrescribe ningún archivo.",
                            name.to_string_lossy()
                        ));
                    }
                }
                resolved_sources.push(source);
            }
            Ok(ResolvedOp {
                target,
                sources: resolved_sources,
                parent,
            })
        }
    }
}

/// Prepara una operación de escritura y devuelve la ficha de confirmación.
/// No escribe nada: solo valida y arma la operación.
#[tauri::command]
pub fn prepare_file_operation(
    state: State<'_, AppState>,
    request: FileOpRequest,
    origin: String,
) -> Result<PendingOperation, String> {
    let profile = state.profile()?;
    let action = request.action();
    ensure_permitted(&profile, action)?;

    let roots = paths::canonical_roots(&all_roots(&profile));
    if roots.is_empty() {
        return Err("No hay ninguna carpeta autorizada configurada.".to_string());
    }

    let resolved = resolve_request(&request, &roots)?;
    let (title, summary, details) = describe(&request, &resolved);

    let operation = PendingOperation {
        id: uuid::Uuid::new_v4().to_string(),
        action: action.to_string(),
        title,
        summary,
        details,
        requires_confirmation: true,
        expires_at: chrono::DateTime::from_timestamp_millis(now_ms() + PENDING_TTL_MS)
            .map(|t| t.to_rfc3339())
            .unwrap_or_else(now_iso),
    };

    state.write(|inner: &mut Inner| {
        purge_expired(&mut inner.pending);
        inner.pending.insert(
            operation.id.clone(),
            crate::state::ArmedOperation {
                operation: operation.clone(),
                request: request.clone(),
                origin: origin.clone(),
                created_at_ms: now_ms(),
            },
        );
    })?;

    Ok(operation)
}

/// Descarta las operaciones que ya caducaron.
fn purge_expired(pending: &mut HashMap<String, crate::state::ArmedOperation>) {
    let now = now_ms();
    pending.retain(|_, armed| now - armed.created_at_ms <= PENDING_TTL_MS);
}

/// Confirma o rechaza la operación pendiente.
///
/// Al aprobar se revalida contra las raíces actuales: entre la preparación y el
/// clic del usuario el perfil pudo cambiar o el disco pudo responder distinto.
#[tauri::command]
pub fn confirm_file_operation(
    state: State<'_, AppState>,
    operation_id: String,
    approved: bool,
    origin: String,
) -> Result<FileOpOutcome, String> {
    let armed = state.try_write(|inner: &mut Inner| {
        purge_expired(&mut inner.pending);
        match inner.pending.remove(&operation_id) {
            Some(armed) if now_ms() - armed.created_at_ms <= PENDING_TTL_MS => Ok(armed),
            Some(_) => Err("La operación caducó. Vuelve a pedirla.".to_string()),
            None => Err("No hay ninguna operación pendiente con ese identificador.".to_string()),
        }
    })?;

    // El backend es la autoridad de la auditoría: registra aquí cada desenlace
    // (aprobado, rechazado, denegado o fallido) con un identificador real, en
    // vez de fiarse de lo que envíe el frontend.
    let latency_ms = (now_ms() - armed.created_at_ms).max(0) as u64;
    let origin = if origin.trim().is_empty() {
        armed.origin.clone()
    } else {
        origin
    };
    let action = armed.operation.action.clone();

    if !approved {
        let audit_id = record(
            &state,
            &action,
            "cancelled",
            &origin,
            String::new(),
            "Operación cancelada por el usuario.".to_string(),
            false,
            latency_ms,
            None,
        )?;
        return Ok(FileOpOutcome {
            status: "cancelled".to_string(),
            message: "Operación cancelada. No he modificado nada.".to_string(),
            affected: Vec::new(),
            audit_id,
        });
    }

    let profile = state.profile()?;
    ensure_permitted(&profile, &action)?;
    let roots = paths::canonical_roots(&all_roots(&profile));
    let resolved = match resolve_request(&armed.request, &roots) {
        Ok(resolved) => resolved,
        Err(error) => {
            let audit_id = record(
                &state,
                &action,
                "denied",
                &origin,
                String::new(),
                format!("Revalidación fallida: {error}"),
                true,
                latency_ms,
                Some(error),
            )?;
            return Ok(FileOpOutcome {
                status: "denied".to_string(),
                message: "La operación ya no es válida. No he modificado nada.".to_string(),
                affected: Vec::new(),
                audit_id,
            });
        }
    };

    let affected = match &armed.request {
        FileOpRequest::CreateFolder { .. } => match std::fs::create_dir(&resolved.target) {
            Ok(()) => vec![resolved.target.to_string_lossy().to_string()],
            Err(error) => {
                let detail = format!("No se pudo crear la carpeta: {error}");
                let audit_id = record(
                    &state,
                    &action,
                    "error",
                    &origin,
                    resolved.target.to_string_lossy().to_string(),
                    detail.clone(),
                    true,
                    latency_ms,
                    Some(detail.clone()),
                )?;
                return Ok(FileOpOutcome {
                    status: "error".to_string(),
                    message: detail,
                    affected: Vec::new(),
                    audit_id,
                });
            }
        },
        FileOpRequest::CreateFile { .. } => match std::fs::File::create(&resolved.target) {
            Ok(_) => vec![resolved.target.to_string_lossy().to_string()],
            Err(error) => {
                let detail = format!("No se pudo crear el archivo: {error}");
                let audit_id = record(
                    &state,
                    &action,
                    "error",
                    &origin,
                    resolved.target.to_string_lossy().to_string(),
                    detail.clone(),
                    true,
                    latency_ms,
                    Some(detail.clone()),
                )?;
                return Ok(FileOpOutcome {
                    status: "error".to_string(),
                    message: detail,
                    affected: Vec::new(),
                    audit_id,
                });
            }
        },
        FileOpRequest::Move { .. } => {
            let mut moved = Vec::new();
            for source in &resolved.sources {
                let name = source
                    .file_name()
                    .map(PathBuf::from)
                    .ok_or("Un elemento no tiene nombre; no se puede mover.")?;
                let destination = resolved.target.join(name);
                if let Err(error) = move_path(source, &destination) {
                    let detail = format!(
                        "Se movieron {} de {} elemento(s). Falló «{}»: {error}",
                        moved.len(),
                        resolved.sources.len(),
                        source.display()
                    );
                    let audit_id = record(
                        &state,
                        &action,
                        "error",
                        &origin,
                        resolved.target.to_string_lossy().to_string(),
                        detail.clone(),
                        true,
                        latency_ms,
                        Some(detail.clone()),
                    )?;
                    return Ok(FileOpOutcome {
                        status: "error".to_string(),
                        message: detail,
                        affected: moved,
                        audit_id,
                    });
                }
                moved.push(destination.to_string_lossy().to_string());
            }
            moved
        }
    };

    let summary = match &armed.request {
        FileOpRequest::CreateFolder { .. } => {
            format!("Carpeta creada en «{}».", resolved.parent.display())
        }
        FileOpRequest::CreateFile { .. } => {
            format!("Archivo creado en «{}».", resolved.parent.display())
        }
        FileOpRequest::Move { .. } => {
            format!("Elementos movidos a «{}».", resolved.target.display())
        }
    };
    let audit_id = record(
        &state,
        &action,
        "success",
        &origin,
        resolved.target.to_string_lossy().to_string(),
        summary.clone(),
        true,
        latency_ms,
        None,
    )?;

    Ok(FileOpOutcome {
        status: "success".to_string(),
        message: summary,
        affected,
        audit_id,
    })
}

/// Registra el desenlace de una operación de escritura y devuelve su ID.
#[allow(clippy::too_many_arguments)]
fn record(
    state: &AppState,
    action: &str,
    status: &str,
    origin: &str,
    target: String,
    summary: String,
    confirmed: bool,
    latency_ms: u64,
    error: Option<String>,
) -> Result<String, String> {
    crate::audit::append(
        state,
        AuditInput {
            action: action.to_string(),
            target,
            summary,
            status: status.to_string(),
            confirmed,
            origin: origin.to_string(),
            latency_ms,
            error,
        },
    )
    .map(|entry| entry.id)
}

/// Mueve un archivo o una carpeta. `fs::rename` falla entre volúmenes, así
/// que se recurre a copiar y borrar cuando el destino está en otra unidad.
fn move_path(source: &Path, destination: &Path) -> Result<(), String> {
    if let Some(name) = source.file_name() {
        if paths::is_shell_reference(name.to_string_lossy().as_ref()) {
            return Err(format!(
                "«{}» es un script o un intérprete: no se puede mover para ejecutarlo.",
                name.to_string_lossy()
            ));
        }
    }
    match std::fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(_) if source.is_dir() => {
            copy_dir_recursive(source, destination)?;
            std::fs::remove_dir_all(source)
                .map_err(|e| format!("se copió pero no se pudo borrar el original: {e}"))?;
            Ok(())
        }
        Err(_) => {
            std::fs::copy(source, destination).map_err(|e| format!("no se pudo copiar: {e}"))?;
            std::fs::remove_file(source)
                .map_err(|e| format!("se copió pero no se pudo borrar el original: {e}"))?;
            Ok(())
        }
    }
}

/// Copia una carpeta de forma recursiva, sin seguir enlaces simbólicos.
fn copy_dir_recursive(source: &Path, destination: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destination)
        .map_err(|e| format!("no se pudo crear «{}»: {e}", destination.display()))?;
    let entries = std::fs::read_dir(source)
        .map_err(|e| format!("no se pudo leer «{}»: {e}", source.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("no se pudo leer una entrada: {e}"))?;
        let file_type = entry
            .file_type()
            .map_err(|e| format!("no se pudo leer el tipo de una entrada: {e}"))?;
        let from = entry.path();
        let to = destination.join(entry.file_name());
        if file_type.is_symlink() {
            continue;
        } else if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)
                .map_err(|e| format!("no se pudo copiar «{}»: {e}", from.display()))?;
        }
    }
    Ok(())
}

/// Descarta una operación pendiente sin registrarla como ejecución.
#[tauri::command]
pub fn cancel_file_operation(
    state: State<'_, AppState>,
    operation_id: String,
) -> Result<(), String> {
    state.write(|inner: &mut Inner| {
        purge_expired(&mut inner.pending);
        inner.pending.remove(&operation_id);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use walkdir::WalkDir;

    #[test]
    fn matches_by_extension() {
        assert!(matches("informe.PDF", ".pdf"));
        assert!(!matches("informe.pdf", ".doc"));
        assert!(!matches("pdf-informe.txt", ".pdf"));
    }

    #[test]
    fn matches_by_substring_case_insensitive() {
        assert!(matches("Informe Final.docx", "informe"));
        assert!(matches("notas.txt", "TAS"));
        assert!(!matches("notas.txt", "factura"));
    }

    #[test]
    fn matches_pascalcase_and_accents_and_stems() {
        // El caso real del usuario:
        let filename = "Dialnet-LosEstudiosDeCasosComoEnfoqueMetodologico-5757749.pdf";
        assert!(matches(
            filename,
            "estudios de casos como enfoques metodológicos"
        ));
        assert!(matches(
            filename,
            "estudios de casos como enfoques metodologicos"
        ));
        assert!(matches(filename, "enfoque metodologico"));
        assert!(matches(filename, "estudios de caso"));
    }

    #[test]
    fn empty_query_never_matches() {
        assert!(!matches("cualquier.txt", ""));
        assert!(!matches("cualquier.txt", "   "));
    }

    #[test]
    fn finds_file_under_canonicalized_root() {
        // Regresión: en Windows `canonicalize` devuelve la raíz con prefijo
        // verbatim (`\\?\C:\…`). Si el recorrido parte de la raíz sin
        // canonicalizar, `path.starts_with(root)` es falso para toda entrada y
        // la búsqueda devuelve siempre cero resultados.
        let base = std::env::temp_dir().join(format!("aster_find_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("hola.pdf"), b"x").unwrap();

        let canonical = std::fs::canonicalize(&base).unwrap();

        let mut found = false;
        for entry in WalkDir::new(&canonical)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if entry.depth() == 0 {
                continue;
            }
            let path = entry.path();
            if !path.starts_with(&canonical) {
                continue;
            }
            if let Some(hit) = to_hit(path, "downloads") {
                if matches(&hit.name, "hola.pdf") {
                    assert!(
                        !hit.path.starts_with(r"\\?\"),
                        "la ruta mostrada no debe conservar el prefijo verbatim: {}",
                        hit.path
                    );
                    assert_eq!(
                        std::fs::canonicalize(&hit.path).unwrap(),
                        canonical.join("hola.pdf")
                    );
                    found = true;
                }
            }
        }
        assert!(found, "no se encontró hola.pdf bajo la raíz canonicalizada");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn matches_specific_filename_with_extension() {
        // Caso real: «busca pago.pdf en Documentos».
        assert!(matches("pago.pdf", "pago.pdf"));
        assert!(matches("Pago.PDF", "pago.pdf"));
        assert!(matches("pago (1).pdf", "pago.pdf"));
        assert!(matches("comprobante de pago.pdf", "pago.pdf"));
        assert!(!matches("informe.pdf", "pago.pdf"));
    }

    #[test]
    fn finds_shallow_file_before_descending_into_large_folder() {
        // Regresión: el recorrido antiguo era DFS y, si la primera carpeta del
        // nivel tenía muchas entradas, agotaba el tope antes de ver un archivo
        // suelto en la raíz (p. ej. «pago.pdf» justo en Documentos).
        let base = std::env::temp_dir().join(format!("aster_bfs_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("carpeta-grande")).unwrap();
        for i in 0..40 {
            let name = format!("relleno-{i}.pdf");
            std::fs::write(base.join("carpeta-grande").join(name), b"x").unwrap();
        }
        std::fs::write(base.join("pago.pdf"), b"x").unwrap();

        let hits = search_files(&[base.clone()], "pago.pdf", 1, false).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "pago.pdf");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn prunes_work_folders_but_not_the_root_itself() {
        assert!(should_skip_dir(Path::new("proyecto/node_modules")));
        assert!(should_skip_dir(Path::new("proyecto/src-tauri/target")));
        assert!(!should_skip_dir(Path::new("Documentos/pago.pdf")));
    }

    #[test]
    fn folders_only_excludes_files() {
        // «Busca la carpeta Andi»: solo debe devolver la carpeta, no Andi.zip
        // ni los archivos de Andicod.
        let base = std::env::temp_dir().join(format!("aster_folders_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("Andi")).unwrap();
        std::fs::write(base.join("Andi.zip"), b"x").unwrap();

        let hits = search_files(&[base.clone()], "Andi", 10, true).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].is_directory);
        assert_eq!(hits[0].name, "Andi");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn preview_of_text_files_returns_no_text() {
        // Las tarjetas nunca muestran letras del contenido: si no hay imagen,
        // el frontend pinta el logo del formato.
        let base = std::env::temp_dir().join(format!("aster_textprev_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("notas.txt");
        std::fs::write(&file, "Contenido que no debe aparecer como vista previa").unwrap();

        let preview = preview_of(&file).unwrap();
        assert!(preview.data_url.is_none());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn preview_of_images_returns_a_jpeg_data_url() {
        let base = std::env::temp_dir().join(format!("aster_imgprev_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("foto.png");
        // 1000 px de ancho: debe reducirse a PREVIEW_MAX_WIDTH.
        image::RgbImage::from_pixel(1000, 400, image::Rgb([200, 40, 90]))
            .save(&file)
            .unwrap();

        let preview = preview_of(&file).unwrap();
        let data_url = preview.data_url.expect("debe traer miniatura");
        assert!(data_url.starts_with("data:image/jpeg;base64,"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn preview_of_unsupported_extension_is_empty() {
        let base = std::env::temp_dir().join(format!("aster_empty_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("contrato.bin");
        std::fs::write(&file, [0u8, 1, 2, 3, 0, 255, 128, 64]).unwrap();

        let preview = preview_of(&file).unwrap();
        assert!(preview.data_url.is_none());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn deep_exact_match_wins_over_shallow_partial_matches() {
        // Regresión: antes el recorrido se detenía al juntar `limit` resultados
        // parciales en la raíz, así que un archivo exacto en una subcarpeta
        // nunca llegaba a devolverse.
        let base = std::env::temp_dir().join(format!("aster_rank_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("Carpeta")).unwrap();
        for i in 0..30 {
            std::fs::write(base.join(format!("informe-{i:02}.pdf")), b"x").unwrap();
        }
        std::fs::write(base.join("Carpeta").join("informe.pdf"), b"x").unwrap();

        let hits = search_files(&[base.clone()], "informe", 5, false).unwrap();
        assert_eq!(hits.len(), 5);
        assert_eq!(hits[0].name, "informe.pdf");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn partial_multiword_query_fills_remaining_results() {
        let base = std::env::temp_dir().join(format!("aster_loose_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("tesis_final.docx"), b"x").unwrap();

        let hits = search_files(&[base.clone()], "informe tesis", 5, false).unwrap();
        assert!(hits.iter().any(|hit| hit.name == "tesis_final.docx"));

        let _ = std::fs::remove_dir_all(&base);
    }

    /// Construye un ZIP mínimo con una entrada almacenada (sin compresión).
    fn write_stored_zip(path: &Path, filename: &str, content: &[u8]) {
        let name = filename.as_bytes();
        let mut out = Vec::new();
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(content);
        let cd_offset = out.len() as u32;
        out.extend_from_slice(b"PK\x01\x02");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(name);
        let cd_size = out.len() as u32 - cd_offset;
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn shell_thumbnail_pipeline_returns_image_data_url() {
        let base = std::env::temp_dir().join(format!("aster_shellprev_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("muestra.png");
        image::RgbImage::from_pixel(320, 200, image::Rgb([20, 140, 220]))
            .save(&file)
            .unwrap();

        let url = shell_thumbnail_data_url(&file, false).expect("el shell debe devolver miniatura");
        assert!(
            url.starts_with("data:image/jpeg;base64,") || url.starts_with("data:image/png;base64,"),
            "data URL inesperada: {}",
            &url[..url.len().min(40)]
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn docx_embedded_thumbnail_is_used_as_cover_image() {
        let base = std::env::temp_dir().join(format!("aster_docxthumb_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("portada.docx");
        // Cabecera JPEG mínima: basta con comprobar que se devuelve como imagen.
        let embedded = [0xFFu8, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        write_stored_zip(&file, "docProps/thumbnail.jpeg", &embedded);

        let url = embedded_office_thumbnail_data_url(&file).expect("debe extraer la miniatura");
        assert!(url.starts_with("data:image/jpeg;base64,"));

        let _ = std::fs::remove_dir_all(&base);
    }
}

/* ------------------------------------------------------------------ */
/* Vista previa de archivos                                            */
/* ------------------------------------------------------------------ */

/** Ancho máximo de la miniatura que se envía al frontend. */
const PREVIEW_MAX_WIDTH: u32 = 480;
/** Calidad del JPEG de la miniatura (0-100). */
const PREVIEW_JPEG_QUALITY: u8 = 75;
/** Tope de lectura para no decodificar archivos enormes en la vista previa. */
const PREVIEW_MAX_INPUT_BYTES: u64 = 40 * 1024 * 1024;

/// Vista previa de un resultado de búsqueda: solo imagen (portada o miniatura).
/// Si no hay imagen, el frontend dibuja el logo del formato del archivo.
#[derive(Serialize)]
pub struct FilePreview {
    /// Imagen lista para usar en `src` (`data:image/jpeg;base64,...`).
    #[serde(rename = "dataUrl")]
    pub data_url: Option<String>,
}

impl FilePreview {
    fn empty() -> Self {
        Self { data_url: None }
    }
}

/// Devuelve una miniatura/portada de la imagen o del documento si existe.
///
/// Nunca devuelve texto: las tarjetas muestran la imagen del contenido o, si
/// no hay ninguna, el logo del formato. Se genera bajo demanda (una llamada por
/// tarjeta) para no penalizar la búsqueda. La ruta se revalida contra las
/// carpetas autorizadas igual que `reveal_in_folder`.
#[tauri::command]
pub async fn file_preview(state: State<'_, AppState>, path: String) -> Result<FilePreview, String> {
    paths::ensure_plain_text(&path, "ruta")?;
    let profile = state.profile()?;
    let allowed = paths::canonical_roots(&all_roots(&profile));
    let resolved = paths::resolve_in_roots(&path, &allowed, false)?;
    if !resolved.is_file() {
        return Ok(FilePreview::empty());
    }
    preview_of(&resolved)
}

/// Tope de tamaño para leer documentos usados en la vista previa.
const PREVIEW_DOC_MAX_BYTES: u64 = 30 * 1024 * 1024;
/// Tope de bytes descomprimidos de un ZIP/stream para no agotar memoria.
const PREVIEW_DECOMPRESSED_MAX: usize = 3 * 1024 * 1024;

/// Elige la mejor vista previa posible según la extensión del archivo.
/// Solo devuelve imágenes: si no hay miniatura o portada, la tarjeta pinta el
/// logo del formato (nunca texto del contenido).
fn preview_of(path: &Path) -> Result<FilePreview, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
    if meta.len() == 0 {
        return Ok(FilePreview::empty());
    }

    match ext.as_str() {
        // Formatos que el crate `image` decodifica: se reducen a miniatura JPEG.
        "png" | "jpg" | "jpeg" => Ok(FilePreview {
            data_url: Some(thumbnail_data_url(path)?),
        }),
        // Formatos que WebView2 pinta directamente y que el crate no decodifica:
        // se envían tal cual, con un tope de tamaño.
        "gif" | "bmp" | "webp" | "svg" | "ico" => {
            if meta.len() > PREVIEW_MAX_INPUT_BYTES {
                return Ok(FilePreview::empty());
            }
            let bytes = std::fs::read(path)
                .map_err(|e| format!("No se pudo leer la imagen: {e}"))?;
            let mime = match ext.as_str() {
                "gif" => "image/gif",
                "bmp" => "image/bmp",
                "webp" => "image/webp",
                "svg" => "image/svg+xml",
                _ => "image/x-icon",
            };
            Ok(FilePreview {
                data_url: Some(format!(
                    "data:{mime};base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                )),
            })
        }
        // Documentos y presentaciones: portada real que genera Windows (PDF,
        // Office, OpenDocument, RTF…), miniatura incrustada o icono del shell.
        "pdf" | "doc" | "docx" | "docm" | "xls" | "xlsx" | "xlsm" | "ppt" | "pptx"
        | "pptm" | "odt" | "ods" | "odp" | "rtf" | "ofd" | "xps" | "epub" => {
            if meta.len() > PREVIEW_DOC_MAX_BYTES {
                return Ok(FilePreview::empty());
            }
            document_preview(path)
        }
        // Vídeos y audio: miniatura/portada del shell de Windows.
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "mp3" | "wav" | "flac" | "m4a"
        | "ogg" => {
            if meta.len() > PREVIEW_MAX_INPUT_BYTES {
                return Ok(FilePreview::empty());
            }
            match shell_thumbnail_data_url(path, true) {
                Some(data_url) => Ok(FilePreview {
                    data_url: Some(data_url),
                }),
                None => Ok(FilePreview::empty()),
            }
        }
        // Texto, código, carpetas comprimidas y desconocidos: sin imagen, la
        // tarjeta muestra el logo del formato.
        _ => Ok(FilePreview::empty()),
    }
}

/* ------------------- Portadas / miniaturas del shell -------------------- */

/// Vista previa de un documento: portada real (miniatura del shell), miniatura
/// incrustada en el documento o icono grande del shell. Si no hay imagen, se
/// devuelve vacío para que el frontend pinte el logo del formato.
fn document_preview(path: &Path) -> Result<FilePreview, String> {
    // 1) Portada real generada por el shell (primera página/viñeta).
    if let Some(data_url) = shell_thumbnail_data_url(path, false) {
        return Ok(FilePreview {
            data_url: Some(data_url),
        });
    }
    // 2) Miniatura guardada dentro del documento Office.
    if let Some(data_url) = embedded_office_thumbnail_data_url(path) {
        return Ok(FilePreview {
            data_url: Some(data_url),
        });
    }
    // 3) Icono grande del shell como imagen.
    if let Some(data_url) = shell_thumbnail_data_url(path, true) {
        return Ok(FilePreview {
            data_url: Some(data_url),
        });
    }
    Ok(FilePreview::empty())
}

/// Miniatura que algunos documentos Office guardan dentro del ZIP
/// (`docProps/thumbnail.jpeg`). Es la portada que muestra el Explorador.
fn embedded_office_thumbnail_data_url(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let entries = list_zip_entries(&bytes)?;
    let entry = entries.iter().find(|entry| {
        let name = entry.name.to_ascii_lowercase();
        name == "docprops/thumbnail.jpeg"
            || name == "docprops/thumbnail.jpg"
            || name == "docprops/thumbnail.png"
    })?;
    let data = read_zip_entry(&bytes, entry)?;
    if data.len() > 2 * 1024 * 1024 {
        return None;
    }
    let mime = if entry.name.to_ascii_lowercase().ends_with(".png") {
        "image/png"
    } else {
        "image/jpeg"
    };
    Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&data)
    ))
}

/// Pide al shell de Windows la miniatura (portada) o el icono grande del
/// archivo. Es lo mismo que usa el Explorador para pintar la vista previa.
#[cfg(windows)]
fn shell_thumbnail_data_url(path: &Path, allow_icon: bool) -> Option<String> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, IBindCtx, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        SHCreateItemFromParsingName, IShellItemImageFactory, SIIGBF, SIIGBF_BIGGERSIZEOK,
        SIIGBF_SCALEUP, SIIGBF_THUMBNAILONLY,
    };

    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = init.is_ok();
        let result = (|| -> Option<String> {
            let wide: Vec<u16> = path
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let factory: IShellItemImageFactory =
                SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None::<&IBindCtx>).ok()?;
            let size = SIZE {
                cx: PREVIEW_MAX_WIDTH as i32,
                cy: PREVIEW_MAX_WIDTH as i32,
            };
            // Primero solo miniatura real (portada); si el archivo no tiene
            // proveedor de miniaturas, se acepta el icono grande del shell.
            let flags = SIIGBF(
                SIIGBF_THUMBNAILONLY.0 | SIIGBF_BIGGERSIZEOK.0 | SIIGBF_SCALEUP.0,
            );
            let hbitmap: HBITMAP = match factory.GetImage(size, flags) {
                Ok(hbitmap) => hbitmap,
                Err(_) if allow_icon => {
                    let fallback = SIIGBF(SIIGBF_BIGGERSIZEOK.0 | SIIGBF_SCALEUP.0);
                    factory.GetImage(size, fallback).ok()?
                }
                Err(_) => return None,
            };
            if hbitmap.is_invalid() {
                return None;
            }
            let bitmap = (|| -> Option<String> {
                let mut info = BITMAP::default();
                if GetObjectW(
                    HGDIOBJ(hbitmap.0),
                    size_of::<BITMAP>() as i32,
                    Some(&mut info as *mut _ as *mut c_void),
                ) == 0
                {
                    return None;
                }
                let width = info.bmWidth;
                let height = info.bmHeight;
                if width <= 0 || height <= 0 || width > 2048 || height > 2048 {
                    return None;
                }
                let hdc = CreateCompatibleDC(None);
                if hdc.is_invalid() {
                    return None;
                }
                let mut bmi = BITMAPINFO::default();
                bmi.bmiHeader = BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // filas de arriba abajo
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                };
                let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
                let lines = GetDIBits(
                    hdc,
                    hbitmap,
                    0,
                    height as u32,
                    Some(pixels.as_mut_ptr() as *mut c_void),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                let _ = DeleteDC(hdc);
                if lines == 0 {
                    return None;
                }
                let any_alpha = pixels.chunks_exact(4).any(|p| p[3] != 0);
                let not_all_opaque = pixels.chunks_exact(4).any(|p| p[3] != 255);
                if any_alpha && not_all_opaque {
                    // La miniatura trae transparencia: se conserva en PNG.
                    let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
                    for p in pixels.chunks_exact(4) {
                        let alpha = p[3] as u32;
                        let unpremultiply = |v: u8| -> u8 {
                            if alpha > 0 && alpha < 255 {
                                (((v as u32) * 255) / alpha).min(255) as u8
                            } else {
                                v
                            }
                        };
                        rgba.extend_from_slice(&[
                            unpremultiply(p[2]),
                            unpremultiply(p[1]),
                            unpremultiply(p[0]),
                            p[3],
                        ]);
                    }
                    let img = image::RgbaImage::from_raw(width as u32, height as u32, rgba)?;
                    encode_png_data_url(img)
                } else {
                    let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
                    for p in pixels.chunks_exact(4) {
                        rgb.extend_from_slice(&[p[2], p[1], p[0]]);
                    }
                    let img = image::RgbImage::from_raw(width as u32, height as u32, rgb)?;
                    encode_jpeg_data_url(&img, 82)
                }
            })();
            let _ = DeleteObject(HGDIOBJ(hbitmap.0));
            bitmap
        })();
        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(windows))]
fn shell_thumbnail_data_url(_path: &Path, _allow_icon: bool) -> Option<String> {
    None
}

fn encode_jpeg_data_url(image: &image::RgbImage, quality: u8) -> Option<String> {
    let mut buffer: Vec<u8> = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buffer);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, quality)
        .encode_image(image)
        .ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&buffer)
    ))
}

fn encode_png_data_url(image: image::RgbaImage) -> Option<String> {
    let mut buffer: Vec<u8> = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buffer);
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut cursor, image::ImageOutputFormat::Png)
        .ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&buffer)
    ))
}

/* ------------------------- Office / OpenDocument ------------------------- */

/// Entrada del directorio central de un ZIP.
struct ZipEntry {
    name: String,
    method: u16,
    comp_size: usize,
    local_offset: usize,
}

fn list_zip_entries(bytes: &[u8]) -> Option<Vec<ZipEntry>> {
    if bytes.len() < 22 {
        return None;
    }
    // Busca el End Of Central Directory (puede haber hasta 64 KB de comentario).
    let min = bytes.len().saturating_sub(65557);
    let mut eocd = None;
    let mut i = bytes.len() - 22;
    loop {
        if &bytes[i..i + 4] == b"PK\x05\x06" {
            let comment_len = u16::from_le_bytes([bytes[i + 20], bytes[i + 21]]) as usize;
            if i + 22 + comment_len <= bytes.len() {
                eocd = Some(i);
                break;
            }
        }
        if i == min {
            break;
        }
        i -= 1;
    }
    let eocd = eocd?;
    let count = u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]) as usize;
    let cd_size = u32::from_le_bytes([
        bytes[eocd + 12],
        bytes[eocd + 13],
        bytes[eocd + 14],
        bytes[eocd + 15],
    ]) as usize;
    let cd_offset = u32::from_le_bytes([
        bytes[eocd + 16],
        bytes[eocd + 17],
        bytes[eocd + 18],
        bytes[eocd + 19],
    ]) as usize;
    let end = cd_offset.checked_add(cd_size)?.min(bytes.len());
    let mut pos = cd_offset;
    let mut entries = Vec::new();
    for _ in 0..count {
        if pos + 46 > bytes.len() || &bytes[pos..pos + 4] != b"PK\x01\x02" {
            break;
        }
        let method = u16::from_le_bytes([bytes[pos + 10], bytes[pos + 11]]);
        let comp_size = u32::from_le_bytes([
            bytes[pos + 20],
            bytes[pos + 21],
            bytes[pos + 22],
            bytes[pos + 23],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 30], bytes[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[pos + 32], bytes[pos + 33]]) as usize;
        let local_offset = u32::from_le_bytes([
            bytes[pos + 42],
            bytes[pos + 43],
            bytes[pos + 44],
            bytes[pos + 45],
        ]) as usize;
        if pos + 46 + name_len > bytes.len() {
            break;
        }
        let name = String::from_utf8_lossy(&bytes[pos + 46..pos + 46 + name_len])
            .replace('\\', "/");
        entries.push(ZipEntry {
            name,
            method,
            comp_size,
            local_offset,
        });
        pos = pos
            .saturating_add(46 + name_len + extra_len + comment_len);
        if pos > end && pos > bytes.len() {
            break;
        }
    }
    Some(entries)
}

fn read_zip_entry(bytes: &[u8], entry: &ZipEntry) -> Option<Vec<u8>> {
    let off = entry.local_offset;
    if off + 30 > bytes.len() || &bytes[off..off + 4] != b"PK\x03\x04" {
        return None;
    }
    let name_len = u16::from_le_bytes([bytes[off + 26], bytes[off + 27]]) as usize;
    let extra_len = u16::from_le_bytes([bytes[off + 28], bytes[off + 29]]) as usize;
    let start = off.checked_add(30 + name_len + extra_len)?;
    let end = start.checked_add(entry.comp_size)?;
    if end > bytes.len() {
        return None;
    }
    let raw = &bytes[start..end];
    match entry.method {
        0 => Some(raw.to_vec()),
        8 => {
            let decoder = DeflateDecoder::new(raw);
            let mut out = Vec::new();
            decoder
                .take(PREVIEW_DECOMPRESSED_MAX as u64)
                .read_to_end(&mut out)
                .ok()?;
            Some(out)
        }
        _ => None,
    }
}

/// Reduce la imagen a `PREVIEW_MAX_WIDTH` y la codifica como JPEG en Base64.
fn thumbnail_data_url(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
    if meta.len() > PREVIEW_MAX_INPUT_BYTES {
        return Err("El archivo es demasiado grande para una vista previa.".to_string());
    }

    let image = image::open(path)
        .map_err(|e| format!("No se pudo decodificar la imagen: {e}"))?;
    let resized = if image.width() > PREVIEW_MAX_WIDTH {
        let height = ((image.height() as f32 * PREVIEW_MAX_WIDTH as f32
            / image.width() as f32)
            .round() as u32)
            .max(1);
        image.resize_exact(PREVIEW_MAX_WIDTH, height, FilterType::Triangle)
    } else {
        image
    };

    let rgb = resized.to_rgb8();
    let mut buffer: Vec<u8> = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buffer);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, PREVIEW_JPEG_QUALITY)
        .encode_image(&rgb)
        .map_err(|e| format!("No se pudo codificar la miniatura: {e}"))?;

    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&buffer)
    ))
}

/* ------------------------------------------------------------------ */
/* Revelar en el Explorador                                            */
/* ------------------------------------------------------------------ */

/// Muestra una ruta en el Explorador de Windows (carpeta abierta o archivo
/// seleccionado). Solo acepta rutas existentes dentro de las carpetas
/// autorizadas: la misma guarda que protege buscar, crear y mover.
#[tauri::command]
pub fn reveal_in_folder(state: State<'_, AppState>, path: String) -> Result<String, String> {
    paths::ensure_plain_text(&path, "ruta")?;
    let profile = state.profile()?;
    let allowed = paths::canonical_roots(&all_roots(&profile));
    let resolved = paths::resolve_in_roots(&path, &allowed, false)?;
    let display = resolved.to_string_lossy().to_string();
    if resolved.is_dir() {
        crate::win::shell_execute(&display, "")?;
    } else {
        crate::win::shell_execute("explorer.exe", &format!("/select,\"{display}\""))?;
    }
    Ok(format!("He mostrado «{display}» en el Explorador."))
}
