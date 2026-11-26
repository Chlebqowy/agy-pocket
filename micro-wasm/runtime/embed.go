package runtime

import "embed"

//go:embed syntax/*.yaml
var SyntaxFS embed.FS
