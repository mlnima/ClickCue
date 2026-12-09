import Foundation
import HuggingFace
import MLXDecisions
import MLXHuggingFace
import MLXLMCommon
import Tokenizers

enum WorkerError: Error { case arguments, request, answer }

@main
struct Worker {
    static func emit(_ json: [String: Any]) throws {
        let data = try JSONSerialization.data(withJSONObject: json)
        try FileHandle.standardOutput.write(contentsOf: data + Data([10]))
    }

    static func main() async throws {
        let args = CommandLine.arguments
        guard args.count == 3, let context = Int(args[2]) else { throw WorkerError.arguments }
        let model = try await DecisionModelFactory.shared.loadContainer(
            from: URL(fileURLWithPath: args[1]),
            using: #huggingFaceTokenizerLoader()
        )
        try emit(["ready": true])
        while let line = readLine() {
            do {
                try await decide(line, model: model, context: context)
            } catch {
                try emit(["error": String(describing: error)])
            }
        }
    }

    static func decide(_ line: String, model: DecisionContainer, context: Int) async throws {
        guard
            let wire = try JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any],
            let questions = wire["questions"] as? [String: Any],
            let action = questions["action"] as? [String: Any],
            let criteria = action["criteria"] as? [String: String],
            let instructions = action["instructions"] as? String,
            let images = wire["images"] as? [String],
            let media = images.first, let url = URL(string: media), url.scheme == "data",
            let state = wire["state"]
        else { throw WorkerError.request }
        let labels = criteria.keys.sorted()
        let options = labels.map { DecisionOption($0, description: criteria[$0]) }
        let data = try JSONSerialization.data(withJSONObject: state, options: [.sortedKeys])
        let response = try await model.predict(
            state: .text(String(decoding: data, as: UTF8.self)),
            questions: ["action": .choice(instructions, options: options)],
            images: [.url(url)],
            options: .init(tokenBudget: context)
        )
        guard let answer = response.answers.first, case .choice(let label) = answer.value
        else { throw WorkerError.answer }
        let scores = Dictionary(uniqueKeysWithValues: zip(labels, answer.probabilities))
        try emit(["answers": ["action": ["choice": label, "probabilities": scores]]])
    }
}
