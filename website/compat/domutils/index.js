// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

// domutils 4.1.0 holds the security fixes, but no longer re-exports these
// domhandler checks, which cheerio and css-select still call on it. Remove this
// once they depend on domutils 4 themselves.
const { isTag, isCDATA, isText, isComment, isDocument, hasChildren } = require("domhandler");
module.exports = { ...require("domutils-patched"), isTag, isCDATA, isText, isComment, isDocument, hasChildren };
