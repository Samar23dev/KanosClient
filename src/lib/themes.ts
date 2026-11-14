export type ThemeId =
  | 'light'
  | 'dark'
  | 'one-dark'
  | 'one-light'
  | 'vscode-dark'
  | 'vscode-light'
  | 'github-dark'
  | 'dracula'
  | 'nord'
  | 'catppuccin'
  | 'kanos-dark'
  | 'kanos-light';

export interface ThemeDefinition {
  id: ThemeId;
  name: string;
  category: 'dark' | 'light';
  accentPreview: string;
  bgPreview: string;
}

export const DARK_THEMES: ThemeDefinition[] = [
  {
    id: 'one-dark',
    name: 'One Dark Pro',
    category: 'dark',
    accentPreview: '#61afef',
    bgPreview: '#282c34',
  },
  {
    id: 'vscode-dark',
    name: 'VS Code Dark+',
    category: 'dark',
    accentPreview: '#007acc',
    bgPreview: '#1e1e1e',
  },
  {
    id: 'github-dark',
    name: 'GitHub Dark',
    category: 'dark',
    accentPreview: '#58a6ff',
    bgPreview: '#0d1117',
  },
  {
    id: 'dracula',
    name: 'Dracula',
    category: 'dark',
    accentPreview: '#bd93f9',
    bgPreview: '#282a36',
  },
  {
    id: 'nord',
    name: 'Nord',
    category: 'dark',
    accentPreview: '#88c0d0',
    bgPreview: '#2e3440',
  },
  {
    id: 'catppuccin',
    name: 'Catppuccin Mocha',
    category: 'dark',
    accentPreview: '#cba6f7',
    bgPreview: '#1e1e2e',
  },
  {
    id: 'kanos-dark',
    name: 'Kanos Dark (Default)',
    category: 'dark',
    accentPreview: '#6366f1',
    bgPreview: '#1a1b23',
  },
];

export const LIGHT_THEMES: ThemeDefinition[] = [
  {
    id: 'one-light',
    name: 'One Light Pro',
    category: 'light',
    accentPreview: '#4078f2',
    bgPreview: '#fafafa',
  },
  {
    id: 'vscode-light',
    name: 'VS Code Light+',
    category: 'light',
    accentPreview: '#007acc',
    bgPreview: '#ffffff',
  },
  {
    id: 'kanos-light',
    name: 'Kanos Light (Default)',
    category: 'light',
    accentPreview: '#4f46e5',
    bgPreview: '#ffffff',
  },
];

export const AVAILABLE_THEMES: ThemeDefinition[] = [
  ...DARK_THEMES,
  ...LIGHT_THEMES,
];

export function isDarkTheme(themeId: string): boolean {
  if (themeId === 'dark' || themeId === 'kanos-dark') return true;
  if (themeId === 'light' || themeId === 'kanos-light') return false;
  const found = AVAILABLE_THEMES.find((t) => t.id === themeId);
  if (found) return found.category === 'dark';
  return (
    themeId !== 'light' &&
    themeId !== 'kanos-light' &&
    themeId !== 'vscode-light' &&
    themeId !== 'one-light'
  );
}

export function getSavedTheme(): ThemeId {
  const saved = localStorage.getItem('kanos-theme');
  if (saved === 'dark') return 'dark';
  if (saved === 'light') return 'light';
  if (saved && (AVAILABLE_THEMES.some((t) => t.id === saved) || saved === 'light' || saved === 'dark')) {
    return saved as ThemeId;
  }
  return 'light';
}

export function saveTheme(themeId: ThemeId): void {
  document.documentElement.setAttribute('data-theme', themeId);
  localStorage.setItem('kanos-theme', themeId);
}
