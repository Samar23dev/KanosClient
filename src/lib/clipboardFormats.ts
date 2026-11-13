/**
 * Clipboard formatters mirroring Beekeeper Studio's export & copy capabilities.
 */

export function isTaggedValue(value: unknown): value is { [key: string]: unknown } {
  return value !== null && typeof value === 'object' && !Array.isArray(value) && Object.hasOwn(value, '$kanos_type');
}

export function formatCellValue(value: unknown): string {
  if (value === undefined) return 'DEFAULT';
  if (value === null) return 'NULL';
  if (isTaggedValue(value)) {
    const v = value as { [key: string]: any };
    if (v.$kanos_type === 'blob' && typeof v.hex === 'string' && /^(?:[a-f0-9]{2})*$/i.test(v.hex)) {
      const bytes = v.hex.length / 2;
      return `BLOB x'${v.hex}' (${bytes} ${bytes === 1 ? 'byte' : 'bytes'})`;
    }
    if (v.$kanos_type === 'integer' && typeof v.value === 'string' && /^-?\d+$/.test(v.value)) {
      return `INTEGER ${v.value} (exact)`;
    }
    return `Tagged value (read-only): ${JSON.stringify(value)}`;
  }
  return typeof value === 'object' ? JSON.stringify(value) : String(value);
}

export function quoteIdentifier(name: string, connectionType = 'generic'): string {
  if (connectionType === 'mysql' || connectionType === 'mariadb') {
    return `\`${name.replace(/`/g, '``')}\``;
  }
  return `"${name.replace(/"/g, '""')}"`;
}

export function escapeSqlLiteral(value: unknown, connectionType = 'generic'): string {
  if (value === null || value === undefined) return 'NULL';
  if (typeof value === 'boolean') {
    return connectionType === 'sqlite' ? (value ? '1' : '0') : (value ? 'TRUE' : 'FALSE');
  }
  if (typeof value === 'number') {
    return Number.isFinite(value) ? String(value) : 'NULL';
  }
  if (isTaggedValue(value)) {
    const v = value as { [key: string]: any };
    if (v.$kanos_type === 'blob' && typeof v.hex === 'string') {
      return `x'${v.hex}'`;
    }
    if (v.$kanos_type === 'integer' && typeof v.value === 'string') {
      return v.value;
    }
  }
  if (typeof value === 'object') {
    const jsonStr = JSON.stringify(value);
    return `'${jsonStr.replace(/'/g, "''")}'`;
  }
  const str = String(value);
  return `'${str.replace(/'/g, "''")}'`;
}

/**
 * Format a list of values into a SQL IN clause value list: (val1, val2, ...)
 */
export function formatAsInStatement(values: unknown[], connectionType = 'generic'): string {
  if (values.length === 0) return '()';
  const formatted = values.map((v) => escapeSqlLiteral(v, connectionType));
  return `(${formatted.join(', ')})`;
}

/**
 * Format headers and row cells as a GitHub-flavored Markdown table.
 */
export function formatAsMarkdownTable(headers: string[], rows: unknown[][]): string {
  if (headers.length === 0) return '';
  const cleanCell = (v: unknown): string => {
    if (v === null || v === undefined) return 'NULL';
    const s = formatCellValue(v);
    return s.replace(/\|/g, '\\|').replace(/\r?\n/g, ' ');
  };

  const headerRow = `| ${headers.map(h => h.replace(/\|/g, '\\|')).join(' | ')} |`;
  const separatorRow = `| ${headers.map(() => '---').join(' | ')} |`;
  const dataRows = rows.map((row) => `| ${headers.map((_, i) => cleanCell(row[i])).join(' | ')} |`);

  return [headerRow, separatorRow, ...dataRows].join('\n');
}

/**
 * Format a single row into a complete SQL INSERT statement.
 */
export function formatAsSqlInsert(
  tableName: string,
  fields: string[],
  row: unknown[],
  schemaName?: string | null,
  connectionType = 'generic'
): string {
  const quote = (id: string) => quoteIdentifier(id, connectionType);
  const fullTable = schemaName ? `${quote(schemaName)}.${quote(tableName)}` : quote(tableName);
  const colList = fields.map(quote).join(', ');
  const valList = fields.map((_, idx) => escapeSqlLiteral(row[idx], connectionType)).join(', ');
  return `INSERT INTO ${fullTable} (${colList}) VALUES (${valList});`;
}

/**
 * Format rows as Tab-Separated Values (Excel-friendly).
 */
export function formatAsTsv(rows: unknown[][], headers?: string[]): string {
  const lines: string[] = [];
  if (headers && headers.length > 0) {
    lines.push(headers.map(cleanTsvCell).join('\t'));
  }
  for (const row of rows) {
    lines.push(row.map(cleanTsvCell).join('\t'));
  }
  return lines.join('\n');
}

function cleanTsvCell(v: unknown): string {
  if (v === null || v === undefined) return '';
  const s = typeof v === 'object' ? JSON.stringify(v) : String(v);
  if (s.includes('\t') || s.includes('\n') || s.includes('"')) {
    return `"${s.replace(/"/g, '""')}"`;
  }
  return s;
}

/**
 * Format rows as Comma-Separated Values (RFC 4180).
 */
export function formatAsCsv(rows: unknown[][], headers?: string[]): string {
  const lines: string[] = [];
  if (headers && headers.length > 0) {
    lines.push(headers.map(cleanCsvCell).join(','));
  }
  for (const row of rows) {
    lines.push(row.map(cleanCsvCell).join(','));
  }
  return lines.join('\n');
}

function cleanCsvCell(v: unknown): string {
  if (v === null || v === undefined) return '';
  const s = typeof v === 'object' ? JSON.stringify(v) : String(v);
  if (s.includes(',') || s.includes('\n') || s.includes('"')) {
    return `"${s.replace(/"/g, '""')}"`;
  }
  return s;
}
