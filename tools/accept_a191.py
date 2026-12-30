"""A191. Compare A155 with the contested cross reads in complete matches."""
if __package__:
    from . import accept_a139 as paired, accept_a155 as a155
else:
    import accept_a139 as paired
    import accept_a155 as a155

MODES = ("composure", "aerial_ai")


def fixtures(full):
    # A155 used 5105 to 5111 and replacements up to 5511.
    return paired.fixtures(full, first_seed=6105)


def report(groups, full, simulate=a155.run):
    data = paired.paired_report(groups, full, simulate, fixtures(full), MODES)
    for split in ("overall", "development", "holdout") if full and not data["failures"] else ():
        abandoned = sum("abandoned" in pair["aerial_ai"] for pair in data["forfeits"]
                        if split == "overall" or pair["aerial_ai"]["split"] == split)
        data[split]["targets"]["abandoned"] = dict(range=(0, 0), observed=abandoned,
                                                   met=abandoned == 0)
    return data


if __name__ == "__main__":
    paired.benchmark(__doc__, MODES, fixtures, a155.run, report, "target/a191", a155.EXTRA)
