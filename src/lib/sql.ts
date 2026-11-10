export function quoteIdentifier(name: string, connectionType = 'generic'): string {
  if (connectionType === 'mysql' || connectionType === 'mariadb') return '`' + name.replaceAll('`', '``') + '`';
  if (connectionType === 'sql_server') return '[' + name.replaceAll(']', ']]') + ']';
  return '"' + name.replaceAll('"', '""') + '"';
}

export function selectTableSql(table: string, schema?: string, connectionType = 'generic', limit?: number): string {
  const ref = (schema ? quoteIdentifier(schema, connectionType) + '.' : '') + quoteIdentifier(table, connectionType);
  if (connectionType === 'sql_server') return `SELECT ${limit ? `TOP ${limit} ` : ''}* FROM ${ref};`;
  return `SELECT * FROM ${ref}${limit ? ` LIMIT ${limit}` : ''};`;
}
