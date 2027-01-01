# Creates the sample repository "bookshop" with a merge that has four kinds of conflict.
# Usage: merge-repo.sh <new folder>
set -e
R="$1"; [ ! -e "$R" ] || { echo "exists: $R"; exit 1; }
mkdir -p "$R"; cd "$R"; git init -q -b main
git config user.name "Sam Reader"; git config user.email sam@example.invalid
git config core.autocrlf false; git config commit.gpgsign false; git config core.hooksPath .git/hooks
mkdir -p src/shop docs
order() { cat <<EOF
package shop;

import java.math.BigDecimal;
import java.util.List;

/** One order of a customer. */
public class Order {
    private final List<Item> items;

    public Order(List<Item> items) {
        this.items = items;
    }

$1
    public int size() {
        return items.size();
    }

$2
    @Override
    public String toString() {
        return "Order with " + size() + " items";
    }
}
EOF
}
total() { printf '    public BigDecimal total() {\n%s\n    }\n' "$1"; }
SUM='        return items.stream().map(Item::price).reduce(BigDecimal.ZERO, BigDecimal::add);'
order "$(total "$SUM")
" "" > src/shop/Order.java
printf 'title=Bookshop\r\ngreeting=\xe6\xac\xa2\xe8\xbf\x8e\r\ncurrency=EUR\r\n' > src/shop/messages.properties
printf 'Old notes\n' > docs/notes.txt
printf 'logo\0one' > docs/logo.png
printf '# Bookshop\n\nA small shop.\n' > README.md
git add -A; git commit -q -m "Create the shop"
git switch -q -c feature/discount
order "$(total '        BigDecimal sum = items.stream().map(Item::price).reduce(BigDecimal.ZERO, BigDecimal::add);
        return sum.multiply(discount.factor());')
" "    public boolean isEmpty() {
        return items.isEmpty();
    }
" > src/shop/Order.java
printf 'title=Bookshop\r\ngreeting=\xe6\xac\xa2\xe8\xbf\x8e\xe5\x85\x89\xe4\xb8\xb4\r\ncurrency=EUR\r\n' > src/shop/messages.properties
printf 'New notes\n' > docs/notes.txt
printf 'logo\0two' > docs/logo.png
printf 'Discounts\n' > docs/discounts.md
git add -A; git commit -q -m "Add discounts"
git switch -q main
order "$(total '        BigDecimal sum = items.stream().map(Item::price).reduce(BigDecimal.ZERO, BigDecimal::add);
        return sum.add(shipping);')
" "" > src/shop/Order.java
printf 'title=Bookshop\r\ngreeting=\xe4\xbd\xa0\xe5\xa5\xbd\r\ncurrency=EUR\r\n' > src/shop/messages.properties
git rm -q docs/notes.txt
printf 'logo\0three' > docs/logo.png
printf '# Bookshop\n\nA small shop for books.\n' > README.md
git add -A; git commit -q -m "Add shipping costs"
