export const SQL_WELCOME_QUERY = '-- Welcome to KanosClient!\n-- Start typing your query here…';

export function defaultQueryContent(connectionType: string): string {
  if (connectionType === 'mongodb') {
    return '{"find":"collection_name","filter":{},"limit":100}';
  }
  return SQL_WELCOME_QUERY;
}

export function isSqlWelcomeQuery(content: string | undefined): boolean {
  return content === SQL_WELCOME_QUERY;
}
