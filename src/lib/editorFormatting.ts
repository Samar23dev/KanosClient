export function formatMongoCommand(source: string): string {
  return JSON.stringify(JSON.parse(source), null, 2);
}
