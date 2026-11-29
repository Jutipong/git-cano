/*
 * Commit-graph lane palettes, picked in Commit history settings → Lane colours. Every palette carries ten colours for the
 * dark themes and ten ink tones for the light paper themes. `tests/unit/lanePalettes.test.ts` pins them: contrast against
 * every theme's --canvas (dark ≥ 4.5:1, light ≥ 3:1) and neighbouring lanes — the wrap from lane 9 back to lane 0 included —
 * at least 0.15 apart in OKLab. Focus is the one exception to the spacing rule: its quiet lanes blend on purpose so lane 0
 * (the main line) stands out. Vivid, Classic, System and Pastel keep the product pick of pink, green, blue, orange first.
 */

export type LanePaletteId = 'vivid' | 'classic' | 'system' | 'pastel' | 'cool' | 'warm' | 'earth' | 'jewel' | 'colorblind' | 'focus'

export interface LanePalette {
    id: LanePaletteId
    label: string
    description: string
    dark: readonly string[]
    light: readonly string[]
}

export const DEFAULT_LANE_PALETTE: LanePaletteId = 'vivid'

export const LANE_PALETTES: readonly LanePalette[] = [
    {
        id: 'vivid',
        label: 'Vivid',
        description: 'Highest chroma the screen can show',
        dark: ['#FF99C2', '#00BF34', '#91C1FF', '#E68100', '#A884FF', '#DFBB00', '#E45AEE', '#00DBC1', '#FFA191', '#00B1CE'],
        light: ['#960057', '#004F10', '#0051A0', '#603200', '#4D049B', '#625100', '#690070', '#006154', '#9D0800', '#004855'],
    },
    {
        id: 'classic',
        label: 'Classic',
        description: 'The soft set from earlier versions',
        dark: ['#FF8FB4', '#7BD77F', '#529AF2', '#FFA650', '#00AA92', '#C36EC0', '#B09800', '#BFB0FF', '#DF6B53', '#00DBFF'],
        light: ['#882B4F', '#0E641D', '#003E7F', '#794400', '#00483D', '#5F1C5F', '#4B4000', '#564193', '#721502', '#005D6E'],
    },
    {
        id: 'system',
        label: 'System',
        description: 'The app accent colours',
        dark: ['#FF375F', '#30D158', '#409CFF', '#FF9F0A', '#7D7AFF', '#FFD60A', '#BF5AF2', '#64D2FF', '#FF6961', '#63E6E2'],
        light: ['#A10031', '#00551A', '#00559F', '#633A00', '#3B25A6', '#665400', '#67008D', '#005E7B', '#A30014', '#00504E'],
    },
    {
        id: 'pastel',
        label: 'Pastel',
        description: 'Light and soft; muted ink on light themes',
        dark: ['#FFBFD7', '#8FCD91', '#B8D7FF', '#ECAA74', '#BFADF7', '#EAD482', '#DDA3E0', '#7FEBD7', '#FFC4B9', '#5FCCE5'],
        light: ['#763D55', '#214E24', '#305480', '#623606', '#45366C', '#61510C', '#59315B', '#006154', '#7B3F36', '#004B59'],
    },
    {
        id: 'cool',
        label: 'Cool',
        description: 'Blues, teals and violets, two warm lanes',
        dark: ['#95C9FF', '#75DF8F', '#CEB5FF', '#00A9CD', '#C675CB', '#00DFE8', '#FFAC97', '#00B194', '#7E8EF4', '#BF9000'],
        light: ['#005494', '#00642B', '#5F3D8E', '#004555', '#5D1C62', '#005F63', '#8C3019', '#00483B', '#2C317F', '#4F3900'],
    },
    {
        id: 'warm',
        label: 'Warm',
        description: 'Reds, oranges and golds, two cool lanes',
        dark: ['#FFA098', '#00D9D1', '#EA6F2F', '#319CFC', '#C5C619', '#FF99C2', '#B39600', '#F494F9', '#D18500', '#B179EB'],
        light: ['#902828', '#00605C', '#672600', '#003E70', '#565600', '#892756', '#493C00', '#77307C', '#573400', '#4F2176'],
    },
    {
        id: 'earth',
        label: 'Earth',
        description: 'Muted moss, ochre, clay and slate',
        dark: ['#A8CB86', '#579DCD', '#F7A792', '#35A7B2', '#CDC072', '#CA7B87', '#7CD2AE', '#B98C4A', '#E3A6DD', '#C58457'],
        light: ['#416018', '#003754', '#853C2A', '#003B40', '#625600', '#5C1326', '#006548', '#472D00', '#753D71', '#512500'],
    },
    {
        id: 'jewel',
        label: 'Jewel',
        description: 'Deep saturated hues at one even lightness',
        dark: ['#FF6A95', '#A6AE00', '#65A6FF', '#D99600', '#AA8EFF', '#11C558', '#FF763F', '#00B6DE', '#E66FE1', '#00BEAF'],
        light: ['#8B003E', '#4B4F00', '#004697', '#644300', '#522C9C', '#005B23', '#802A00', '#005367', '#781576', '#00574F'],
    },
    {
        id: 'colorblind',
        label: 'Colorblind-safe',
        description: 'Okabe–Ito hues, lightness alternates per lane',
        dark: ['#EFA81C', '#6CC9FF', '#B27A00', '#3793D6', '#EFE341', '#D1D1D1', '#E08CBA', '#36B78B', '#E36A1C', '#BBE5FF'],
        light: ['#6F4A00', '#004E70', '#4C3200', '#00385C', '#5E5800', '#2E2E2E', '#752A57', '#004F38', '#753000', '#002D43'],
    },
    {
        id: 'focus',
        label: 'Focus',
        description: 'Main line in blue, other lanes quiet',
        dark: ['#409CFF', '#7E9C7E', '#D2A4A3', '#6A9D9A', '#CDA3B6', '#94966E', '#B6AAD0', '#A48F6C', '#8DB8CE', '#AF8974'],
        light: ['#00489F', '#334933', '#694948', '#234A48', '#664856', '#444528', '#564D68', '#4F4026', '#385767', '#563B2C'],
    },
]

const LIGHT_THEMES = new Set(['light', 'light-retro', 'win9x-opencode'])

/** Light paper themes take each palette's ink tones; every other theme takes the dark set. */
export function isLightTheme(theme: string): boolean {
    return LIGHT_THEMES.has(theme)
}

/** An unknown id (a stale persisted value) falls back to the default palette instead of leaving the graph colourless. */
export function lanePaletteColors(id: string, light: boolean): readonly string[] {
    // LANE_PALETTES[0] is the default (Vivid); the unit test keeps it that way.
    const palette = LANE_PALETTES.find(item => item.id === id) ?? LANE_PALETTES[0]
    return light ? palette.light : palette.dark
}
