- **Part variants (roadmap 2.22):** a part can be a variant of another (*Variant of* in the
  parts editor's Data portal tab, `variant_of` in the part data). It stores only what
  differs: every field it leaves empty takes the base part's value when the part is read,
  along a chain of variants. Selecting a variant brings its base into the project, and the
  check `variant_cycle` reports a part that is a variant of itself.
