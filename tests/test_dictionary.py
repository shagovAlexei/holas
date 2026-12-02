from holas.dictionary import apply_dict, load_dict


def rules(tmp_path, body):
    p = tmp_path / "d.txt"
    p.write_text(body)
    return load_dict(p)


def test_whole_word_case_insensitive(tmp_path):
    r = rules(tmp_path, "# comment\n\nклод -> Claude\n")
    assert apply_dict("Клод сказал, клодовый клод.", r) == "Claude сказал, клодовый Claude."


def test_special_chars_and_phrases(tmp_path):
    r = rules(tmp_path, "си плюс плюс -> C++\nc++ -> C++\n")
    assert apply_dict("пишу на си плюс плюс и c++!", r) == "пишу на C++ и C++!"


def test_missing_dict(tmp_path):
    assert load_dict(tmp_path / "nope.txt") == []
