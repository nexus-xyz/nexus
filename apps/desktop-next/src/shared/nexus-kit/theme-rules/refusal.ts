/**
 * Why a theme, a layout or an account choice was refused: a stable `code` and where it applies (`dark.nx-bg`,
 * `layout.focus.width`). The codes are the Rust crate's (`Refusal` in crates/nexus-theme-rules): `not_object`,
 * `unknown_field`, `no_mode`, `empty_mode`, `unknown_token`, `bad_colour`, `translucent_text`, `low_contrast`,
 * `bad_version`, `bad_name`, `bad_description`, `bad_list`, `unknown_id`, `duplicate_id`, `essential_hidden`,
 * `bad_focus_tool`, `bad_width`, `bad_open_on_start`, `bad_url`, `url_not_browser`, `focus_hidden`, `bad_account`,
 * `too_many_imported`, `bad_import_id`, `duplicate_import`, `unknown_choice`, `bad_background`, `bad_asset`,
 * `bad_size`, `bad_horizon`, `bad_sky`, `bad_motion`.
 */
export class Refusal {
  constructor(
    readonly code: string,
    readonly at: string = "",
  ) {}

  /** The same refusal inside `parent` (`focus` becomes `layout.focus`). */
  under(parent: string): Refusal {
    return new Refusal(this.code, this.at === "" ? parent : `${parent}.${this.at}`);
  }

  toString(): string {
    return this.at === "" ? this.code : `${this.code} at ${this.at}`;
  }
}
