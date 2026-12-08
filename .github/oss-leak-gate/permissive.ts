// Test cases for permissive.yml (ts-relaxation-test-name).

// ruleid: ts-relaxation-test-name
it("a write goes through without consent", () => {});

// ruleid: ts-relaxation-test-name
test("tools auto-approve in a new session", () => {});

// ok: ts-relaxation-test-name
it("a refusal without consent shows no prompt", () => {});

// ok: ts-relaxation-test-name
it("a write asks for consent first", () => {});
