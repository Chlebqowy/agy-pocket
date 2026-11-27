/* tslint:disable */
/* eslint-disable */

export class FileTouch {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    action: string;
    added: number;
    name: string;
    path: string;
    removed: number;
}

/**
 * Palette transitions + nebula backdrop (see `orbit_core::fx`).
 */
export class FxEngine {
    free(): void;
    [Symbol.dispose](): void;
    constructor();
    /**
     * Nebula backdrop as RGBA8 (`w * h * 4` bytes) from the current palette. `glow*` are 0..1.
     */
    renderBackdrop(w: number, h: number, glow1: number, glow2: number, glow3: number): Uint8Array;
    /**
     * Decoration tile from the current (animated) palette, RGBA8 unpremultiplied:
     * `kind` 0 = edge (`w` x 1, two periods), 1 = ribbons (repeat after `w / 2`), 2 = blobs.
     * `a1..a3` are the strengths (0..1) for ribbons and blobs.
     */
    renderDecor(kind: number, w: number, h: number, a1: number, a2: number, a3: number): Uint8Array;
    /**
     * Target palette: computed CSS values of `fxTokens()`, in order.
     */
    setTargets(css: string[], link_hue_deg: number, link_sat: number, snap: boolean): void;
    /**
     * Advance by `dt_ms`; returns whether anything is still moving.
     */
    step(dt_ms: number): boolean;
    /**
     * Final CSS value per token (the target of the running transition).
     */
    targetValues(): string[];
    /**
     * Current CSS value per token.
     */
    values(): string[];
}

/**
 * Files one chat message touched. Tool calls arrive as three parallel arrays.
 */
export function extractFiles(titles: string[], inputs: string[], outputs: string[], text: string): FileTouch[];

/**
 * The CSS custom properties [`FxEngine`] animates, in channel order.
 */
export function fxTokens(): string[];

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_filetouch_free: (a: number, b: number) => void;
    readonly __wbg_fxengine_free: (a: number, b: number) => void;
    readonly __wbg_get_filetouch_action: (a: number) => [number, number];
    readonly __wbg_get_filetouch_added: (a: number) => number;
    readonly __wbg_get_filetouch_name: (a: number) => [number, number];
    readonly __wbg_get_filetouch_path: (a: number) => [number, number];
    readonly __wbg_get_filetouch_removed: (a: number) => number;
    readonly __wbg_set_filetouch_action: (a: number, b: number, c: number) => void;
    readonly __wbg_set_filetouch_added: (a: number, b: number) => void;
    readonly __wbg_set_filetouch_name: (a: number, b: number, c: number) => void;
    readonly __wbg_set_filetouch_path: (a: number, b: number, c: number) => void;
    readonly __wbg_set_filetouch_removed: (a: number, b: number) => void;
    readonly extractFiles: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number];
    readonly fxTokens: () => [number, number];
    readonly fxengine_new: () => number;
    readonly fxengine_renderBackdrop: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number];
    readonly fxengine_renderDecor: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number];
    readonly fxengine_setTargets: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly fxengine_step: (a: number, b: number) => number;
    readonly fxengine_targetValues: (a: number) => [number, number];
    readonly fxengine_values: (a: number) => [number, number];
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_alloc: () => number;
    readonly __externref_drop_slice: (a: number, b: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
