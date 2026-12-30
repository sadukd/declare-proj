# Fixture provenance

`typed.xes` was written for this project. It has four traces and six events, with two distinct names and three ordered name sequences. It includes a repeated sequence, an empty trace, event and trace globals, typed attributes, Unicode and XML entities.

The native fixtures are generated during integration tests using the pinned PM-IDE single-file bXES writer and directly constructed native types. They include counts of 3, 2, 1 and 0, plus an optional variant metadata attribute. Their expected counts, sequences and metadata are specified independently of Psilopogon conversion.
