# Owned decision configuration

`decision_configuration::Config::compile(document, blueprint_name, session)`
derives all supported decision configuration from one IR `Value`. It rejects
document structural/schema errors and any document whose normalization would
change its value. Normalization is used as an idempotence check; this API never
silently inserts defaults into the accepted input. Resource identities must be
unique, exactly one Project must exist, and the selected Blueprint must exist.
The existing named-resource, Project scope, extension-type and additional tool
wildcard reference checks also run against the whole document. Manifest-specific
tool capability checks remain the host adapter's responsibility.

The private owned state contains the Project/Blueprint specs, Policy and Shield
resource inventories, complete Live Catalog, selected PolicySet, Fence, Tool
Port and delegation Rules. Only shared getters are exposed. Web and selected
Shield action are resolved through the same decision-input adapter with empty
effective values. No selected Shield means the start action is `Mark`; a missing
referenced Shield fails. Caller mutations of the input after compilation cannot
change this configuration. `allows_domain` checks membership in both Project
and selected Blueprint lists, without claiming caller identity authentication.

The supplied Session role/task facts remain external trusted inputs. Compilation
does not read or hash files, authenticate a pinned snapshot, prove host tool/Fence
enforcement, evaluate Shield content, or certify all semantic checks and reference
relationships. The core must load and authenticate the single pinned snapshot,
then use this same Config for both start-session and Live preparation. A compiled
Config is a structurally/schema-checked consistent source, not a full validation
certificate or runtime authorization.
