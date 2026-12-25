import { luminance } from './contrast'
import { ladderFor, type ThemeKind } from './themeLadder'

export interface AppColors {
  // The surface ladder, darkest to lightest in dark themes: canvas, chrome, pane, raised, overlay, plus the recessed well.
  background: string
  sidebar: string
  surface: string
  raised: string
  overlay: string
  well: string
  border: string
  text: string
  muted: string
  // Optional roles: tertiary text, and the colour of a finished state (falls back to the accent).
  faint?: string
  done?: string
  accent: string
  onAccent: string
  busy: string
  idle: string
  exited: string
  danger: string
  onDanger: string
}

export interface TermColors {
  background: string
  foreground: string
  cursor: string
  cursorAccent: string
  selectionBackground: string
  black: string
  red: string
  green: string
  yellow: string
  blue: string
  magenta: string
  cyan: string
  white: string
  brightBlack: string
  brightRed: string
  brightGreen: string
  brightYellow: string
  brightBlue: string
  brightMagenta: string
  brightCyan: string
  brightWhite: string
}

export interface Theme {
  id: string
  name: string
  kind: ThemeKind
  app: AppColors
  term: TermColors
}

export const DEFAULT_THEME_ID = 'grid-dark'

// A theme that names its own overlay and well keeps its surfaces exactly; any other gets the ladder derived from its pane colour.
type RawTheme = Omit<Theme, 'app'> & { app: Omit<AppColors, 'overlay' | 'well'> & Partial<Pick<AppColors, 'overlay' | 'well'>> }

const RAW_THEMES: RawTheme[] = [
  {
    id: 'grid-dark',
    name: 'Dawsha',
    kind: 'dark',
    app: {
      background: '#07090c',
      sidebar: '#0f1217',
      surface: '#161a22',
      raised: '#1d222c',
      overlay: '#252b37',
      well: '#0d1015',
      border: '#232833',
      text: '#d6dae3',
      muted: '#8a93a6',
      accent: '#34d399',
      onAccent: '#06281c',
      busy: '#f5b54a',
      idle: '#8a93a6',
      exited: '#f87171',
      danger: '#f87171',
      onDanger: '#2a0b0b'
    },
    term: {
      background: '#0d1015',
      foreground: '#d6dae3',
      cursor: '#34d399',
      cursorAccent: '#0d1015',
      selectionBackground: '#2b3a4f',
      black: '#232833',
      red: '#f87171',
      green: '#34d399',
      yellow: '#f5b54a',
      blue: '#60a5fa',
      magenta: '#c084fc',
      cyan: '#22d3ee',
      white: '#d6dae3',
      brightBlack: '#5b6478',
      brightRed: '#fca5a5',
      brightGreen: '#6ee7b7',
      brightYellow: '#fcd34d',
      brightBlue: '#93c5fd',
      brightMagenta: '#d8b4fe',
      brightCyan: '#67e8f9',
      brightWhite: '#f3f4f6'
    }
  },
  {
    id: 'dawsha-cards',
    name: 'Dawsha Cards',
    kind: 'dark',
    app: {
      background: '#0c0e13',
      sidebar: '#11141a',
      surface: '#181c24',
      raised: '#222731',
      overlay: '#2b313d',
      well: '#14171e',
      border: '#232a36',
      text: '#d4d9e2',
      muted: '#9ba4b6',
      faint: '#6e778a',
      done: '#86c5a8',
      accent: '#34d399',
      onAccent: '#06281c',
      busy: '#f5b54a',
      idle: '#8a93a6',
      exited: '#f87171',
      danger: '#f87171',
      onDanger: '#2a0b0b'
    },
    term: {
      background: '#14171e',
      foreground: '#d4d9e2',
      cursor: '#34d399',
      cursorAccent: '#14171e',
      selectionBackground: '#2b3a4f',
      black: '#232833',
      red: '#f87171',
      green: '#34d399',
      yellow: '#f5b54a',
      blue: '#60a5fa',
      magenta: '#c084fc',
      cyan: '#22d3ee',
      white: '#d6dae3',
      brightBlack: '#5b6475',
      brightRed: '#fca5a5',
      brightGreen: '#6ee7b7',
      brightYellow: '#fcd34d',
      brightBlue: '#93c5fd',
      brightMagenta: '#d8b4fe',
      brightCyan: '#67e8f9',
      brightWhite: '#f3f4f6'
    }
  },
  {
    id: 'graphite-cards',
    name: 'Graphite Cards',
    kind: 'dark',
    app: {
      background: '#0f0f0f',
      sidebar: '#131313',
      surface: '#1b1b1b',
      raised: '#222222',
      border: '#2d2d2d',
      text: '#e6e6e6',
      muted: '#a3a3a3',
      accent: '#3ddc97',
      onAccent: '#062a1b',
      busy: '#f2b44c',
      idle: '#a3a3a3',
      exited: '#f47272',
      danger: '#f47272',
      onDanger: '#2a0b0b'
    },
    term: {
      background: '#0d0d0d',
      foreground: '#e6e6e6',
      cursor: '#3ddc97',
      cursorAccent: '#0d0d0d',
      selectionBackground: '#3a3a3a',
      black: '#232833',
      red: '#f87171',
      green: '#34d399',
      yellow: '#f5b54a',
      blue: '#60a5fa',
      magenta: '#c084fc',
      cyan: '#22d3ee',
      white: '#d6dae3',
      brightBlack: '#5b6475',
      brightRed: '#fca5a5',
      brightGreen: '#6ee7b7',
      brightYellow: '#fcd34d',
      brightBlue: '#93c5fd',
      brightMagenta: '#d8b4fe',
      brightCyan: '#67e8f9',
      brightWhite: '#f3f4f6'
    }
  },
  {
    id: 'dawsha-daylight',
    name: 'Dawsha Daylight',
    kind: 'light',
    app: {
      background: '#e2e6e4',
      sidebar: '#edf0ee',
      surface: '#ffffff',
      raised: '#ffffff',
      overlay: '#ffffff',
      well: '#f6f8f7',
      border: '#d3d9d6',
      text: '#16201b',
      muted: '#56625c',
      accent: '#087049',
      onAccent: '#ffffff',
      busy: '#8a5a00',
      idle: '#56625c',
      exited: '#b42323',
      danger: '#b42323',
      onDanger: '#ffffff'
    },
    term: {
      background: '#f6f8f7',
      foreground: '#1b2027',
      cursor: '#0a8f62',
      cursorAccent: '#f6f8f7',
      selectionBackground: '#bfe3d3',
      black: '#1b2027',
      red: '#c4262e',
      green: '#116329',
      yellow: '#6b4300',
      blue: '#0a58c2',
      magenta: '#7a3fc4',
      cyan: '#17707a',
      white: '#46505c',
      brightBlack: '#1a212b',
      brightRed: '#a40e26',
      brightGreen: '#0f6b3a',
      brightYellow: '#7a4d00',
      brightBlue: '#1a6fd6',
      brightMagenta: '#8f4fe0',
      brightCyan: '#1b7c83',
      brightWhite: '#566377'
    }
  },
  {
    id: 'dawsha-daylight-dark',
    name: 'Dawsha Daylight, dark terminal',
    kind: 'light',
    app: {
      background: '#e2e6e4',
      sidebar: '#edf0ee',
      surface: '#ffffff',
      raised: '#ffffff',
      overlay: '#ffffff',
      well: '#f6f8f7',
      border: '#d3d9d6',
      text: '#16201b',
      muted: '#56625c',
      accent: '#087049',
      onAccent: '#ffffff',
      busy: '#8a5a00',
      idle: '#56625c',
      exited: '#b42323',
      danger: '#b42323',
      onDanger: '#ffffff'
    },
    term: {
      background: '#16191f',
      foreground: '#d9dee8',
      cursor: '#34d399',
      cursorAccent: '#16191f',
      selectionBackground: '#2b3a4f',
      black: '#232833',
      red: '#f87171',
      green: '#34d399',
      yellow: '#f5b54a',
      blue: '#60a5fa',
      magenta: '#c084fc',
      cyan: '#22d3ee',
      white: '#d6dae3',
      brightBlack: '#5b6475',
      brightRed: '#fca5a5',
      brightGreen: '#6ee7b7',
      brightYellow: '#fcd34d',
      brightBlue: '#93c5fd',
      brightMagenta: '#d8b4fe',
      brightCyan: '#67e8f9',
      brightWhite: '#f3f4f6'
    }
  },
  {
    id: 'midnight',
    name: 'Midnight',
    kind: 'dark',
    app: {
      background: '#0d1423',
      sidebar: '#121c30',
      surface: '#182539',
      raised: '#203450',
      overlay: '#29405f',
      well: '#0a101d',
      border: '#293956',
      text: '#e4eaf5',
      muted: '#a3b1c8',
      accent: '#74b6ff',
      onAccent: '#061a33',
      busy: '#f5b54a',
      idle: '#93a2bb',
      exited: '#ff8f8f',
      danger: '#ff8f8f',
      onDanger: '#2a0b0b'
    },
    term: {
      background: '#0a101d',
      foreground: '#dbe4f3',
      cursor: '#74b6ff',
      cursorAccent: '#0a101d',
      selectionBackground: '#27415f',
      black: '#293956',
      red: '#f87171',
      green: '#34d399',
      yellow: '#f5b54a',
      blue: '#60a5fa',
      magenta: '#c084fc',
      cyan: '#22d3ee',
      white: '#dbe4f3',
      brightBlack: '#8e9cb5',
      brightRed: '#fca5a5',
      brightGreen: '#6ee7b7',
      brightYellow: '#fcd34d',
      brightBlue: '#93c5fd',
      brightMagenta: '#d8b4fe',
      brightCyan: '#67e8f9',
      brightWhite: '#f3f4f6'
    }
  },
  {
    id: 'graphite',
    name: 'Graphite',
    kind: 'dark',
    app: {
      background: '#191919',
      sidebar: '#202020',
      surface: '#262626',
      raised: '#313131',
      overlay: '#3a3a3a',
      well: '#121212',
      border: '#3c3c3c',
      text: '#e6e6e6',
      muted: '#b0b0b0',
      accent: '#34d399',
      onAccent: '#04261b',
      busy: '#f5b54a',
      idle: '#9a9a9a',
      exited: '#ff8f8f',
      danger: '#ff8f8f',
      onDanger: '#2a0b0b'
    },
    term: {
      background: '#121212',
      foreground: '#dcdcdc',
      cursor: '#34d399',
      cursorAccent: '#121212',
      selectionBackground: '#33423b',
      black: '#3c3c3c',
      red: '#f87171',
      green: '#34d399',
      yellow: '#f5b54a',
      blue: '#60a5fa',
      magenta: '#c084fc',
      cyan: '#22d3ee',
      white: '#dcdcdc',
      brightBlack: '#9a9a9a',
      brightRed: '#fca5a5',
      brightGreen: '#6ee7b7',
      brightYellow: '#fcd34d',
      brightBlue: '#93c5fd',
      brightMagenta: '#d8b4fe',
      brightCyan: '#67e8f9',
      brightWhite: '#f3f4f6'
    }
  },
  {
    id: 'paper',
    name: 'Paper',
    kind: 'light',
    app: {
      background: '#e9edf2',
      sidebar: '#f6f7f9',
      surface: '#ffffff',
      raised: '#f0f2f5',
      overlay: '#ffffff',
      well: '#fafbfc',
      border: '#d0d7e1',
      text: '#151b23',
      muted: '#4d5b6c',
      accent: '#007451',
      onAccent: '#ffffff',
      busy: '#8c4300',
      idle: '#4d5b6c',
      exited: '#a8231b',
      danger: '#a8231b',
      onDanger: '#ffffff'
    },
    term: {
      background: '#fafbfc',
      foreground: '#1a212b',
      cursor: '#007451',
      cursorAccent: '#fafbfc',
      selectionBackground: '#bfe3d3',
      black: '#1b2027',
      red: '#a8231b',
      green: '#0a6a40',
      yellow: '#765000',
      blue: '#1a5cb0',
      magenta: '#7043a0',
      cyan: '#14616d',
      white: '#46505c',
      brightBlack: '#1a212b',
      brightRed: '#a40e26',
      brightGreen: '#0f6b3a',
      brightYellow: '#7a4d00',
      brightBlue: '#1a5cb0',
      brightMagenta: '#7043a0',
      brightCyan: '#14616d',
      brightWhite: '#566377'
    }
  },
  {
    id: 'slate-paper',
    name: 'Slate Paper',
    kind: 'dark',
    app: {
      background: '#14171b',
      sidebar: '#1b1f24',
      surface: '#252a31',
      raised: '#30363e',
      overlay: '#2c3239',
      well: '#1e2227',
      border: '#3b424c',
      text: '#dadfe5',
      muted: '#a4aeba',
      accent: '#45c28d',
      onAccent: '#07140e',
      busy: '#e0aa52',
      idle: '#a4aeba',
      exited: '#f07d72',
      danger: '#f07d72',
      onDanger: '#14171b'
    },
    term: {
      background: '#1e2227',
      foreground: '#dadfe5',
      cursor: '#45c28d',
      cursorAccent: '#1e2227',
      selectionBackground: '#37465a',
      black: '#68707b',
      red: '#e77c74',
      green: '#6cc592',
      yellow: '#d8b565',
      blue: '#7eabe6',
      magenta: '#c595df',
      cyan: '#5fc3c9',
      white: '#c2c9d1',
      brightBlack: '#8892a0',
      brightRed: '#f5a19a',
      brightGreen: '#93dbb0',
      brightYellow: '#ecd08c',
      brightBlue: '#a6c7f2',
      brightMagenta: '#dab6ee',
      brightCyan: '#8fdbe0',
      brightWhite: '#eef1f5'
    }
  },
  {
    id: 'carbon',
    name: 'Carbon',
    kind: 'dark',
    app: {
      background: '#1c2a2c',
      sidebar: '#2a3335',
      surface: '#2c3b3c',
      raised: '#34433c',
      overlay: '#34424a',
      well: '#1a3139',
      border: '#476064',
      text: '#ebf1eb',
      muted: '#b2c4c3',
      accent: '#76d6a3',
      onAccent: '#132d25',
      busy: '#e6c972',
      idle: '#b2c4c3',
      exited: '#ff9090',
      danger: '#ff9090',
      onDanger: '#1c2a2c'
    },
    term: {
      background: '#1a3139',
      foreground: '#ebf1eb',
      cursor: '#76d6a3',
      cursorAccent: '#1a3139',
      selectionBackground: '#42595e',
      black: '#778887',
      red: '#f27f80',
      green: '#7bc58b',
      yellow: '#d5b55d',
      blue: '#7eaded',
      magenta: '#cb91cf',
      cyan: '#60c3c7',
      white: '#cbd8d4',
      brightBlack: '#9aacab',
      brightRed: '#ffaaa0',
      brightGreen: '#a0e6aa',
      brightYellow: '#f2d783',
      brightBlue: '#a9cfff',
      brightMagenta: '#eab5ef',
      brightCyan: '#8be5e6',
      brightWhite: '#ebf1eb'
    }
  },
  {
    id: 'linden',
    name: 'Linden',
    kind: 'light',
    app: {
      background: '#b5c2b5',
      sidebar: '#c1cfbd',
      surface: '#d2dfcd',
      raised: '#b6cbaa',
      overlay: '#dbe5d3',
      well: '#c5d6cb',
      border: '#91a591',
      text: '#13201a',
      muted: '#364b42',
      accent: '#00603e',
      onAccent: '#dbe5d3',
      busy: '#714e00',
      idle: '#364b42',
      exited: '#992632',
      danger: '#992632',
      onDanger: '#ffffff'
    },
    term: {
      background: '#c5d6cb',
      foreground: '#13201a',
      cursor: '#00603e',
      cursorAccent: '#c5d6cb',
      selectionBackground: '#94bca4',
      black: '#101e19',
      red: '#76182b',
      green: '#16512d',
      yellow: '#554600',
      blue: '#1d4088',
      magenta: '#76216d',
      cyan: '#004e56',
      white: '#515952',
      brightBlack: '#44544b',
      brightRed: '#a61327',
      brightGreen: '#00602f',
      brightYellow: '#705100',
      brightBlue: '#1549be',
      brightMagenta: '#9b118c',
      brightCyan: '#005f68',
      brightWhite: '#62695c'
    }
  },
  {
    id: 'fog',
    name: 'Fog',
    kind: 'light',
    app: {
      background: '#adb7c1',
      sidebar: '#b8c1ca',
      surface: '#c5cdd5',
      raised: '#d3d9df',
      overlay: '#cfd6dc',
      well: '#bcc5cd',
      border: '#95a1ac',
      text: '#0e141a',
      muted: '#2a343e',
      accent: '#005c3c',
      onAccent: '#ffffff',
      busy: '#6b4500',
      idle: '#2a343e',
      exited: '#9a1a1a',
      danger: '#9a1a1a',
      onDanger: '#ffffff'
    },
    term: {
      background: '#bcc5cd',
      foreground: '#0e141a',
      cursor: '#005c3c',
      cursorAccent: '#bcc5cd',
      selectionBackground: '#9db4c9',
      black: '#0e141a',
      red: '#811a1a',
      green: '#124d25',
      yellow: '#564000',
      blue: '#194184',
      magenta: '#6c2474',
      cyan: '#004a52',
      white: '#37424d',
      brightBlack: '#303b46',
      brightRed: '#972020',
      brightGreen: '#165b2c',
      brightYellow: '#654c00',
      brightBlue: '#1e4d9b',
      brightMagenta: '#7f2b89',
      brightCyan: '#005963',
      brightWhite: '#596570'
    }
  },
  {
    id: 'stone',
    name: 'Stone',
    kind: 'light',
    app: {
      background: '#c9c5bc',
      sidebar: '#d4d0c8',
      surface: '#e0ddd5',
      raised: '#e9e6df',
      overlay: '#e6e3dc',
      well: '#d8d4cc',
      border: '#b2ada2',
      text: '#1c1a16',
      muted: '#48443c',
      accent: '#006657',
      onAccent: '#ffffff',
      busy: '#7d5000',
      idle: '#48443c',
      exited: '#a8261d',
      danger: '#a8261d',
      onDanger: '#ffffff'
    },
    term: {
      background: '#d8d4cc',
      foreground: '#1c1a16',
      cursor: '#006657',
      cursorAccent: '#d8d4cc',
      selectionBackground: '#bfc6ad',
      black: '#1c1a16',
      red: '#91241d',
      green: '#305717',
      yellow: '#644a00',
      blue: '#244d88',
      magenta: '#7e3069',
      cyan: '#00594c',
      white: '#524d45',
      brightBlack: '#4e4a42',
      brightRed: '#a62b22',
      brightGreen: '#37641b',
      brightYellow: '#755600',
      brightBlue: '#295a9f',
      brightMagenta: '#903778',
      brightCyan: '#006759',
      brightWhite: '#767167'
    }
  },
  {
    id: 'rain',
    name: 'Rain',
    kind: 'light',
    app: {
      background: '#a8b6c4',
      sidebar: '#b9bed2',
      surface: '#c4cfe0',
      raised: '#a9bde0',
      overlay: '#cdd6e9',
      well: '#b7c8d9',
      border: '#8296af',
      text: '#091221',
      muted: '#37435b',
      accent: '#005941',
      onAccent: '#cdd6e9',
      busy: '#684900',
      idle: '#37435b',
      exited: '#932138',
      danger: '#932138',
      onDanger: '#ffffff'
    },
    term: {
      background: '#b7c8d9',
      foreground: '#091221',
      cursor: '#005941',
      cursorAccent: '#b7c8d9',
      selectionBackground: '#8faaca',
      black: '#091221',
      red: '#76182b',
      green: '#16512d',
      yellow: '#554600',
      blue: '#1d4088',
      magenta: '#76216d',
      cyan: '#004e56',
      white: '#50596a',
      brightBlack: '#414b60',
      brightRed: '#a00b21',
      brightGreen: '#005a26',
      brightYellow: '#644d00',
      brightBlue: '#1042b6',
      brightMagenta: '#900482',
      brightCyan: '#005862',
      brightWhite: '#626878'
    }
  },
  {
    id: 'nord',
    name: 'Nord',
    kind: 'dark',
    app: {
      background: '#272c36',
      sidebar: '#2b303b',
      surface: '#2e3440',
      raised: '#3b4252',
      border: '#434c5e',
      text: '#d8dee9',
      muted: '#b8c0d0',
      accent: '#88c0d0',
      onAccent: '#1d2430',
      busy: '#ebcb8b',
      idle: '#b8c0d0',
      exited: '#d98a93',
      danger: '#e0808a',
      onDanger: '#1d2430'
    },
    term: {
      background: '#2e3440',
      foreground: '#d8dee9',
      cursor: '#d8dee9',
      cursorAccent: '#2e3440',
      selectionBackground: '#434c5e',
      black: '#3b4252',
      red: '#bf616a',
      green: '#a3be8c',
      yellow: '#ebcb8b',
      blue: '#81a1c1',
      magenta: '#b48ead',
      cyan: '#88c0d0',
      white: '#e5e9f0',
      brightBlack: '#4c566a',
      brightRed: '#bf616a',
      brightGreen: '#a3be8c',
      brightYellow: '#ebcb8b',
      brightBlue: '#81a1c1',
      brightMagenta: '#b48ead',
      brightCyan: '#8fbcbb',
      brightWhite: '#eceff4'
    }
  },
  {
    id: 'catppuccin-mocha',
    name: 'Catppuccin Mocha',
    kind: 'dark',
    app: {
      background: '#11111b',
      sidebar: '#181825',
      surface: '#1e1e2e',
      raised: '#313244',
      border: '#313244',
      text: '#cdd6f4',
      muted: '#a6adc8',
      accent: '#cba6f7',
      onAccent: '#1e1e2e',
      busy: '#f9e2af',
      idle: '#a6adc8',
      exited: '#f38ba8',
      danger: '#f38ba8',
      onDanger: '#1e1e2e'
    },
    term: {
      background: '#1e1e2e',
      foreground: '#cdd6f4',
      cursor: '#f5e0dc',
      cursorAccent: '#1e1e2e',
      selectionBackground: '#45475a',
      black: '#45475a',
      red: '#f38ba8',
      green: '#a6e3a1',
      yellow: '#f9e2af',
      blue: '#89b4fa',
      magenta: '#f5c2e7',
      cyan: '#94e2d5',
      white: '#bac2de',
      brightBlack: '#585b70',
      brightRed: '#f38ba8',
      brightGreen: '#a6e3a1',
      brightYellow: '#f9e2af',
      brightBlue: '#89b4fa',
      brightMagenta: '#f5c2e7',
      brightCyan: '#94e2d5',
      brightWhite: '#a6adc8'
    }
  },
  {
    id: 'github-light',
    name: 'GitHub Light',
    kind: 'light',
    app: {
      background: '#f6f8fa',
      sidebar: '#f6f8fa',
      surface: '#ffffff',
      raised: '#eef1f4',
      border: '#d0d7de',
      text: '#24292f',
      muted: '#57606a',
      accent: '#0a60c8',
      onAccent: '#ffffff',
      busy: '#8a5a00',
      idle: '#57606a',
      exited: '#c41f2b',
      danger: '#cf222e',
      onDanger: '#ffffff'
    },
    term: {
      background: '#ffffff',
      foreground: '#24292f',
      cursor: '#0969da',
      cursorAccent: '#ffffff',
      selectionBackground: '#b6d6f7',
      black: '#24292f',
      red: '#cf222e',
      green: '#116329',
      yellow: '#4d2d00',
      blue: '#0969da',
      magenta: '#8250df',
      cyan: '#1b7c83',
      white: '#57606a',
      brightBlack: '#1f2328',
      brightRed: '#a40e26',
      brightGreen: '#1a7f37',
      brightYellow: '#633c01',
      brightBlue: '#0969da',
      brightMagenta: '#7043a0',
      brightCyan: '#14616d',
      brightWhite: '#57606a'
    }
  }
]

const matchesKind = (raw: RawTheme): boolean => (luminance(raw.term.background) > 0.4) === (raw.kind === 'light')

function withLadder(raw: RawTheme): Theme {
  const { app, term } = raw
  const ladder = ladderFor(raw.kind, app.surface, app.sidebar)
  const fixed = app.well !== undefined
  const surfaces = fixed
    ? { background: app.background, sidebar: app.sidebar, surface: app.surface, raised: app.raised, overlay: app.overlay ?? ladder.overlay, well: app.well ?? ladder.well }
    : { background: ladder.canvas, sidebar: ladder.chrome, surface: ladder.pane, raised: ladder.raised, overlay: ladder.overlay, well: ladder.well }
  // A terminal of the app's own kind is the well itself, so text and ground stay one surface; a deliberate dark terminal in a light app keeps its colour.
  const terminal = matchesKind(raw) ? { ...term, background: surfaces.well, cursorAccent: surfaces.well } : term
  return { ...raw, app: { ...app, ...surfaces }, term: terminal }
}

export const THEMES: Theme[] = RAW_THEMES.map(withLadder)

// Themes removed in 0.5 and the closest current theme for anyone who had picked one.
const RETIRED_THEMES: Record<string, string> = {
  'tokyo-night': 'dawsha-cards',
  'solarized-dark': 'graphite-cards',
  'gruvbox-dark': 'graphite-cards',
  'solarized-light': 'dawsha-daylight'
}

export function resolveThemeId(id: string): string {
  const current = RETIRED_THEMES[id] ?? id
  return THEMES.some((t) => t.id === current) ? current : DEFAULT_THEME_ID
}

// The terminal's own background decides: Daylight, dark terminal is a light app around a dark terminal.
export const hasLightTerminal = (theme: Theme): boolean => luminance(theme.term.background) > 0.4

export const findTheme = (id: string): Theme => THEMES.find((t) => t.id === resolveThemeId(id)) ?? THEMES[0]
