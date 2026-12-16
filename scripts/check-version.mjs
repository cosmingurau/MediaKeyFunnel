// Usage: node scripts/check-version.mjs [tag]   - fails if the version files disagree, or disagree with the tag.
import { checkedVersion } from './lib.mjs';
console.log(`version ${checkedVersion(process.argv[2])}`);
