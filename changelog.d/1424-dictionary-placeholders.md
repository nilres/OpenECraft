- **Placeholders in the translation dictionary:** one entry translates all texts that differ
  only in their numbers. `Motor %0` covers "Motor 1" to "Motor 40", and `%0.%1kw` with the
  German `%0,%1 kW` turns "1.3kw" into "1,3 kW". This holds for the project's and the system
  dictionary, the missing words, the check and every export in another language. A translation
  that names a placeholder its text does not have is refused. A project with such
  an entry is saved in the newest file format, which older versions refuse to open: they would
  leave the texts untranslated.
